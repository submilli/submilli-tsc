# Known defects

Defects found outside the current issue's scope. Each entry: ID, minimal
repro, observed behavior, the pin's behavior, owning issue. The issue that
fixes an entry removes it in the same change. IDs are never reused.

## I-002 — Clippy does not lint the `baselines` test target

- Repro: `cargo clippy --locked -p submilli-tsc-conformance --test baselines -- -D warnings`
  (2026-10-28, `655a2331`; the target was `-p submilli-tsc --test go_baselines`
  until ARC-007 moved it to the harness crate and renamed it).
- Observed: 87 errors in the harness: 41 in `units_platform/tspath.rs`, the
  rest in other `units_platform` files, `project_lsp`, `tsctests`,
  `tsoptions`, `support/iovfs.rs`, `units_emit/ls_tests.rs`,
  `compiler_runner/harness.rs` and `compiler_runner/child.rs` (two). After
  DEL-001 (2026-10-28), which deleted `project_lsp`, `ls_tests.rs` and the
  content mapper tests of `tsoptions`: 67, in `units_platform` (57),
  `tsctests` (6), `compiler_runner` (3) and `support/iovfs.rs` (1). After
  DEL-003 (2026-10-29), which deleted the emit tests and most `tsctests`
  inputs: 61, in `units_platform` (57), `compiler_runner` (3) and
  `support/iovfs.rs` (1). After DEL-004 (2026-10-29), which deleted the
  fswatch, watch manager and tracing tests and the tsc runner: 58, in
  `units_platform` (54), `compiler_runner` (3) and `support/iovfs.rs` (1);
  the files DEL-004 adds or edits add none. The `clippy` stage of
  `scripts/check.sh` runs `--workspace --all-targets`, which skips the
  target because it is `test = false` (as the old CI did), so no gate sees
  them. Found by FND-002, whose harness edits add none.
  The `soak` target of ARC-005 includes the same harness files and is
  `test = false` too: `--test soak` gives 3 errors, all in those files
  (`compiler_runner/child.rs` two, `support/iovfs.rs` one), none in `soak.rs`.
- Pin behavior: not applicable (test code).
- Owner: SAF-001, which brings the lint ratchet and decides how test code is
  linted; most of the affected files are deleted earlier with their
  subsystems (DEL-001, DEL-003, DEL-004).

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
- Owner: SAF-003 (the parser's nesting limit and budget); if the time is in
  the checker, SAF-002's budget at the expression checker's entry.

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
- Owner: SAF-003, whose nesting limit keeps source below these depths (its
  acceptance has 20,000-deep type literals), with the checker's own bound in SAF-013.
  Both choose limits from frame sizes measured after ARC-010.

## I-011 — A factory SourceFile with no published file reads file 0

- Repro: read `source_file_info` of a factory SourceFile whose path is no file of
  the `Ast` it is read with, with a published file 0 (found by the ARC-002 review,
  2026-10-31). No source input reaches this: a factory SourceFile takes the path of a
  program file.
- Observed: `published_source_file` gives `Node::NIL`, whose file index is 0, so the
  read gives the info of file 0 where one is published, and panics `file 0 is not
  published` where none is. The base reads file 0 the same way on a miss with a
  program, and panicked in `prog()` with none.
- Pin behavior: not applicable (Go copies the fields onto the factory node).
- Owner: SAF-004, which gives the accessors `Option`s.

## I-012 — Deep object literals and long member chains take minutes

- Repro: a file of a 20,000-deep object literal `{a:{a:...}}`, or a 300,000-member chain
  `a.b.b...`, checked with `submilli-tsc check` (found by the ARC-002 review,
  2026-10-31; the base and ARC-002 behave alike).
- Observed: the literal did not end in 280 s on either binary; the chain took 149 s on
  the base and 110 s on ARC-002. Deep array types `let x: number[][]...` grow faster than
  their depth on both: 0.2 s at 5,000 levels, 1.6 s (base) and 1.1 s (ARC-002) at 20,000,
  9.2 s and 5.7 s at 50,000, and ARC-002 did not end in 10 minutes at 2,000,000.
- Pin behavior: not measured; the product must end such input within its budget.
- Owner: SAF-003 (nesting limit), with SAF-002's work budget and SAF-013 if the time is
  in the checker.

## I-013 — A spelling suggestion is quadratic in the length of a name

- Repro: `const long_<n x's> = 1;` then the same name plus `y` on the next line, checked
  with `submilli-tsc check` (found by the ARC-011 review, 2026-11-02). A file with a 600 KB
  name and a 1.2 MB string key takes minutes.
- Observed, on the base and on ARC-011 alike: at n = 2,000, 4,000 and 8,000 the run costs
  1.21, 1.44 and 2.34 G instructions over 1.14 G with no misspelling: four times more per
  doubling. Long names with no misspelling and long strings stay flat to 80,000.
- Pin behavior: not measured; the product must end such input within its budget.
- Owner: SAF-002's work budget.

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
- Owner: SAF-002's work budget.
