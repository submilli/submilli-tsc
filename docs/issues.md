# Known defects

Defects found outside the current issue's scope. Each entry: ID, minimal
repro, observed behavior, the pin's behavior, owning issue. The issue that
fixes an entry removes it in the same change. IDs are never reused.

## I-001 — Workspace tests race on the process-global node store

- Repro: `cargo test --release --locked --workspace` on macOS (2026-10-28,
  fork point `620020295`).
- Observed: 11 tests fail with `another thread published node stores while
  this thread built stores` (`crates/ts_goport/src/ast/store.rs:1352`) or
  panics in `ast/fields.rs:41` and `ast/node.rs:2397` that follow from it,
  in `format`, `ls`, `effect`, `api` and `tests/print_scope.rs`. All pass with
  `--test-threads=1`.
- Pin behavior: not applicable (the Go checker has no process-global node
  store).
- Owner: ARC-003 removes the global store. Until then `scripts/check.sh`
  runs tests with one test thread (`RUST_TEST_THREADS=1`). DEL-001 deleted
  the `format`, `ls` and `api` tests among them (and the twelfth, a
  formatter test that read `checker.ts` from the Go checkout); DEL-002
  deleted the `effect` ones.

## I-002 — Clippy does not lint the `go_baselines` test target

- Repro: `cargo clippy --locked -p ts_goport --test go_baselines -- -D warnings`
  (2026-10-28, `655a2331`).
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
  `crates/ts_goport/src/scanner_util.rs:1621` (the line and column of the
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
  `crates/ts_goport/src/diagnostics_loc.rs:242` when the diagnostic is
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

## I-007 — Freed synthetic flow slots stay on the loading thread

- Repro: a thread that loads, checks and releases many program versions
  (the `multi_program` drivers, a host that reuses one thread for many
  compiles), each with functions whose type predicate is inferred and used
  (`check_if_expression_refines_parameter` makes about 3 synthetic flow
  nodes per such parameter). Found by the DEL-006 review (2026-10-29).
- Observed: `free_synthetic_flow_owner` (`checker/extras.rs`) frees the flow
  nodes of a released version but keeps their slots as `None`, so a slot
  never names another flow node; the slot list grows by one word per
  synthetic flow node ever made on the thread. At the base a released
  program's checker worker freed its whole list when it ended.
- Pin behavior: not applicable (Go's GC frees the flow nodes).
- Owner: ARC-004, which makes the synthetic arenas and flow nodes checker-
  or program-owned state; then a release drops the whole list.

## I-008 — A JS file accepts a type assertion with no diagnostic

- Repro: `allowJs` and `checkJs`, `a.js` holding `var v = <string>undefined;`
  (found by the DEL-008 review, 2026-10-30; corpus case
  `jsFileCompilationTypeAssertions`, excluded as `jsx`).
- Observed: no diagnostic; `v` is typed `string`. Since DEL-008 (D-046) JS
  files parse in the standard language variant, so `<string>` is a type
  assertion, and no JS diagnostic covers a `TypeAssertionExpression`.
- Pin behavior: the JSX variant parses `<string>` as a JSX element and
  reports TS17008 and TS1005; Go's JS diagnostics cover `AsExpression` only
  (parser.go:6855), as the JSX variant never made a type assertion in a JS
  file.
- Owner: DEL-010, which deletes JavaScript inputs, so no JS file reaches the
  checker; `submilli` mode never has JS input (`js-input`). Pick it up only
  if DEL-010 keeps any JS input.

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
