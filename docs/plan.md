# Plan

Turn this fork of ts-rust (a complete Rust port of the TypeScript 7 checker)
into Submilli's compiler front end: a type checker only, memory safe and free
of panics on untrusted input, written as Rust rather than Go in Rust, enforcing
Submilli's stricter language, and producing the runtime's `TypedAst`,
`PackageDeclaration` and diagnostics that LLMs can act on.

Statuses: `Planned`, `Ready`, `In progress`, `Review`, `Blocked`, `Done`. An
issue is `Ready` when every dependency is `Done`. Finishing an issue promotes
its newly unblocked dependents. One issue is `In progress` or `Review` at a
time. Work through the `implement-plan-issue` skill
(`.agents/skills/implement-plan-issue/SKILL.md`); selection is the first
`Ready` row in table order unless the user names one. The loop script
`scripts/implement-plan-issue-loop.sh` runs one fresh agent session per issue.

Tags in the Issue column: `perf` adds the performance reviewer and requires
timings before and after.

## Starting point (measured 2026-10-28)

- Fork point `620020295` (pingdotgg/ts-rust `main`, 2026-10-27); pinned
  TypeScript `microsoft/TypeScript@3e9236361fa97a9e6c685f4833ac457ae2d8c50a`
  (7.1.0-beta), checked out read-only at `~/git/refs/typescript`.
- 876k lines of Rust; `crates/ts_goport/src` is 739k. About 53% of it
  (≈395k lines: LSP and language service, API, Effect, emit, CLI and build,
  port-only performance work) has no inbound reference from the checker,
  binder or parser. Survey: `docs/research/2026-10-28-ts-rust-survey.md`.
- Conformance: the ported compiler runner passes **13,728 of 13,728**
  configurations in every baseline kind (`error`, `types`, `symbols`, emit
  kinds), 1,720 configurations skipped by the Go runner, in 166 s with 12 jobs
  on this Mac (`TS_GO_REPO=~/git/refs/typescript/tsc`).
- Workspace tests: 3 min; 11 failures with parallel test threads from the
  process-global node store ("another thread published node stores while
  this thread built stores", `ast/store.rs:1352`; I-001), all passing with
  one test thread and `TS_GO_REPO` set, which `scripts/check.sh` does.
- Panic surface outside tests: 641 `panic!`, 775 `.expect(`, 309 `.unwrap()`,
  118 `go_assert!` (live in release), 216 `go_panic*`, 341 emulated Go nil
  dereferences, 1,532 `borrow_mut()`, about 6.4k unchecked indexes, 87
  `catch_unwind`, 31 `process::exit`; about 302 mutable statics and 139
  thread-local cells; every worker thread reserves a 1 GiB stack and the parser
  has no nesting limit. Every crate root allows `clippy::all` and
  `clippy::pedantic`, so no lint applies today.
- The runtime (`~/git/submilli-public` at `e983a4f3`) compiles in the host
  process: `parse_script` → `infer` → `rules` → `capture` → `desugar` →
  `codegen` → Wasm. This compiler replaces the first three and hands the
  runtime the same `TypedAst`, `PackageDeclaration` and diagnostics
  (`docs/runtime-contract.md`).

## Shape of the work

Pin semantics are never re-derived. The fork already has them, and every issue
keeps them: `pin` mode is the regression oracle (D-002, D-003), and no issue
may change a `pin` result except by deleting a listed feature. DEL, ARC, SAF
and CLN change no behavior at all. The product's differences arrive only in
`submilli` mode (PRF, INT, DIA): gates and hooks that only add diagnostics,
the recorded `model` and `relax` rows, the typed AST and the hints.

1. **Foundation** (FND): replace the upstream project's process with this one;
   the conformance floor.
2. **Strip** (DEL): delete every subsystem a checker does not need, one
   subsystem per issue. The floor holds except configurations of the deleted
   feature, each listed. Expect the code base to halve.
3. **Ownership and structure** (ARC): one owned program per compilation, no
   process globals, thread-locals or leaks; semantic modules instead of Go
   line-range files; crates along the dependency spine; Go standard-library
   emulation replaced by std. Behavior-preserving.
4. **Safety, front end** (SAF-001 to SAF-006): the panic ratchet and crash
   corpus on the final layout, then the error, budget and boundary types, then
   scanner, parser, AST, binder and program free of panics and bounded.
5. **Diagnostics model** (DIA-001): structured diagnostics with typed hints
   and three renderers, before any new diagnostic is written.
6. **Profile gate** (PRF-000, PRF-001): the hook table, `submilli` mode in the
   harness, the syntax gate and the feature flags.
7. **Integration** (INT-001 to INT-008): the runtime's API and types, the
   global scope from `PackageDeclaration`s, Submilli module resolution, typed-AST
   recording and lowering, `PackageDeclaration` export, the Submilli rules.
8. **Profile rules** (PRF-002 to PRF-010): the type-level rules of
   `docs/divergences.md`, then the profile closure over the whole corpus and
   the runtime's own suite.
9. **LLM hints** (DIA-002 to DIA-005): member, name, call, assignment and
   repair hints, and an evaluation set.
10. **Safety, checker** (SAF-007 to SAF-014): the checker and type printer free
    of panics and bounded, area by area.
11. **Proof and hardening** (INT-009, HRD): the runtime compiling through this
    compiler; fuzzing, budgets, the production lint gate, determinism,
    performance.
12. **Cleanup** (CLN): provenance markers, non-strict option branches,
    documentation.

The ordering puts deletions first (each later issue then touches half the
code), ownership before safety (the node store's global reads sit under every
accessor that SAF would otherwise edit twice), and the ratchet after the
module reshuffle (per-file counts are meaningless while code moves between
files).

## Gates

```text
scripts/check.sh                 # plan, selftest, refs, fmt, codegen, clippy, tests, baselines, ratchet (from SAF-001)
scripts/check.sh --conformance   # plus the corpus floor in pin mode (and submilli mode from PRF-000)
```

Harness modes: `pin` (test directives as written, except that there is no
`target`: the language level is always the newest; `lib.*.d.ts` supplied by the
harness as test data; the oracle) and `submilli` (fixed options, the Submilli
prelude and `PackageDeclaration`s as the only library, gate and hooks; from
PRF-000). The product never sees `lib.*.d.ts` (D-025).
In `submilli` mode a configuration is `pass`, `strict:<row>`,
`excluded:<feature>` or `option-mismatch`; for the same options its
diagnostics include every `pin` diagnostic unless a `model` or `relax` row of
`docs/divergences.md` explains the difference.

## Decisions taken

D-001 to D-022 in `docs/decisions.md`, taken while writing this plan (D-021
and D-022 are the operator's). The operator can reverse any of them by
editing the log and the affected rows. Differences from the runtime's
contract (API, `PackageDeclaration`, `TypedAst`) are not decided by agents:
they are proposed in `docs/contract-divergences.md` and wait for the
operator's approval (D-022).
The list of removals, rejections, flags and rule changes is
`docs/divergences.md`; every row names its owner issue below.

## Issues

| ID | Status | Issue | Depends on | Acceptance |
|---|---|---|---|---|
| FND-001 | Done | Repository reset (R-01): delete the upstream project's process and infrastructure (`docs/typechecker-*`, `docs/goport-*`, `docs/history.md`, benchmarks, probes, reviews, project inputs and wave files, `docs/effect-diagnostics.md`, `recommendations.md`, `ts-rust-recovery-plan.html`, `UPSTREAM.*`, `scripts/goport` and the other upstream scripts, `npm/`, the release/bench/testbox workflows, `crates/ts_goport/scripts` release tooling); `docs/upstream.md` records the pin and fork point; README rewritten for this fork; `rust-toolchain.toml` (D-011); the harness's `DEFAULT_GO_REPO` becomes `~/git/refs/typescript/tsc` and `scripts/fetch-references.sh` provides it; `scripts/check.sh` (written with this plan; tests run with one test thread until ARC-003, I-001) kept green; `.github/workflows/ci.yml` runs `scripts/check.sh` | — | `scripts/check.sh` and `scripts/check.sh --conformance` pass from a clean checkout after `scripts/fetch-references.sh`; `rg -i 'blacksmith\|zbook\|dbook\|testbox\|typechecker-state\|/home/theo'` matches nothing outside `docs/research/`; corpus unchanged (13,728 pass); README states what the fork is and links this plan |
| FND-002 | Done | Conformance floor (D-003): `scripts/conformance.sh` runs the compiler runner over the whole corpus (`COMPILER_RUNNER_RESULTS`, jobs = cores); committed `conformance/baseline.tsv.gz` (every configuration × kind with its status at the fork point); `conformance/exclusions.tsv` (kind, configuration pattern, excluded feature, owner issue, evidence); `scripts/conformance-compare.py` fails on a lost pass not covered by an exclusion, on an exclusion whose owner is not `In progress`, `Review` or `Done` (D-030), and reports new passes and unused exclusions; `scripts/check.sh --conformance` uses it | FND-001 | Baseline committed (13,728 passing configurations per kind); self-tests: a doctored results file that loses one pass fails, an exclusion without an owner fails, the real run passes; run time in the work item |
| DEL-001 | Ready | Delete the language service, LSP, project service, formatter, token navigation, API server, IPC, JSON-RPC, content mappers, file watching (R-02, R-03), the `ts_goport` top crate and `goport_lsproto`, and `crates/ts_wasm` with the `wasm` profile and the `wasm32`/WASI-gated code of the retained crates (R-04, D-012, D-028), with their tests and oracles; `checker/services.rs` and `checker/exports.rs` stay as the host query API; the `contentmapper` baseline kind is excluded | FND-002 | Code and tests gone; floor holds with only `contentmapper` excluded; lines before and after recorded; `check.sh --conformance` green |
| DEL-002 | Planned | Delete Effect-TS diagnostics (R-05): `effect/`, `effect_catalog`, data, tests (FND-001 deleted `scripts/effect`, D-026); cut the three checker hooks and `CompilerOptions.effect` with its plugin parsing | DEL-001 | No Effect code or option remains; floor holds with no new exclusion |
| DEL-003 | Planned | Delete JavaScript emit (R-06): emitter, transformers, declaration emit, source maps, transpile, the emit resolver and its `Checker` fields, the pseudochecker and pseudo node builder, output paths, the emit pool and dts twin in `program.rs`; the harness stops producing `output`, `sourcemap` and `sourcemaprecord`; configurations whose `.errors.txt` holds declaration-emit diagnostics are excluded per configuration as `declaration-emit`, with the codes as evidence | DEL-002 | Floor holds except the three emit kinds and the listed `declaration-emit` configurations (count recorded); checker diagnostics that emit-related options trigger (`isolatedModules`, `verbatimModuleSyntax`, ...) still pass |
| DEL-004 | Planned | Delete the command line, build mode, incremental, watch, tracing, pprof, project references, `--init`, `--showConfig` and help (R-07), after moving `drop_in_background` and `CompileTimes`; one thin CLI remains: `submilli-tsc check <paths> [--json]`, reading files and printing diagnostics | DEL-003 | One binary; the `tsctests` baselines and build tests are gone; the probe in `docs/diagnostics.md` runs through the CLI; floor holds; project-reference configurations, if any, excluded with evidence |
| DEL-005 | Planned | Delete port-only performance machinery (R-08): `--fast`, lazy members, `flow_skip`, the hand-proved memos (identmatch1, distribution memo, `member_mask`, `UnionCalls`), THP guard, jemalloc, PGO/BOLT/memfast, every `GOPORT_*` switch, the lib parse and bind snapshots and blobs (D-018), `resolve_ahead` `perf` | DEL-004 | Floor holds with no new exclusion; `rg GOPORT_` matches nothing; corpus wall time and three project timings before and after in the work item |
| DEL-006 | Planned | Single-threaded compilation (R-09, D-005): one checker per program on the caller's thread; sequential parse and bind; delete the checker pool, `GoThread`, wait groups, `errgroup`, Go `context` and timers where threading was their only use `perf` | DEL-005 | No thread spawn remains in compiler code; one `TypeId` space per program; floor holds; timings recorded |
| DEL-007 | Planned | Delete localization and unused Go standard-library emulation (R-10): `locale.rs`, `diagnostics_loc.rs`, `data/loc`, `--locale`, `gostd::{collate, norm, url, netip}` and their data | DEL-006 | English messages only; floor holds |
| DEL-008 | Planned | Delete JSX (R-11): `.tsx` never enters a program and `jsx*` options are gone; delete the checker's JSX modules and branches and the parser and scanner JSX paths; configurations that need JSX are excluded as `jsx` | DEL-007 | Floor holds except the listed `jsx` configurations (each has a `.tsx` unit or a `jsx` directive; count recorded) |
| DEL-009 | Planned | Delete decorator checking and its options (R-12); the parser keeps parsing decorators so `submilli` mode can reject them; configurations containing decorators are excluded as `decorators` | DEL-008 | Floor holds except the listed `decorators` configurations; no decorator option remains |
| DEL-010 | Planned | Delete JavaScript inputs (R-13): `.js`/`.jsx`/`.mjs`/`.cjs` never enter a program, `allowJs`/`checkJs` are gone; delete the JSDoc type reparser, CommonJS and expando binding and the `is_in_js_file` branches; JSDoc comment parsing stays for TypeScript tags; split into binder and checker issues first if one change is not reviewable | DEL-009 | Floor holds except the listed `js` configurations; no JS-only branch remains; TypeScript `@deprecated` configurations still pass |
| DEL-011 | Planned | Configuration surface (R-14, R-20): delete the `target`, `lib`, `noLib`, `module` and `moduleResolution` options, fixing the checker's language level at the newest (D-025), and the harness passes `lib.*.d.ts` as ordinary declaration files; delete tsconfig and jsconfig loading, `extends`, `references`, plugins, `files`/`include` globbing and every option of a removed feature; `CompilerOptions` becomes an owned struct of checking options (not interned, not `&'static`); the harness parses `// @option` directives with a dev-only table; configurations setting a removed option are excluded as `option:<name>` | DEL-010 | Floor holds except the listed option exclusions; every `CompilerOptions` field has a reader; the library never reads a configuration file; `rg -i 'languageversion\|script_target'` finds no remaining branch on the target; configurations whose results depend on another target are listed as `option:target` with evidence |
| ARC-001 | Planned | Ownership design: map how the node store (`ast/store.rs`, `FILE_BLOCKS`), `prog()` and `&'static GoProgram`, synthetic node arenas, the interner and lib names, print scopes, `LinkStore`s and leaked arenas depend on each other after DEL; choose the model (an owned per-compilation `Program` passed as context, or a scoped session handle) with a prototype on one subsystem and its measured corpus cost; write `docs/architecture.md`; re-plan ARC-002 to ARC-005 with the migration order and call-site counts | DEL-011 | Decision recorded with the prototype's timing; `docs/architecture.md` committed; ARC rows updated; the prototype keeps the floor |
| ARC-002 | Planned | Program and options ownership (R-16): `GoProgram`, `prog()`, `CURRENT`/`DEFAULT`/`MULTI` and leaked `&'static CompilerOptions` become an owned `Program` with the lifetime ARC-001 chose | ARC-001 | `rg "prog\(\)\|&'static GoProgram\|&'static CompilerOptions"` matches nothing; two programs with different options compile in one process with the same results as separately; floor holds |
| ARC-003 | Planned | Node store ownership (R-16): the process-global `FILE_BLOCKS`/`HIGH_BLOCKS` registry, atomic node records, pooled blocks and freeable file versions become per-program arenas owned by `Program` `perf` | ARC-002 | No static node registry; the workspace tests pass with default test threads and `check.sh` stops forcing one thread; floor holds; timings recorded |
| ARC-004 | Planned | Synthetic nodes, print scopes, interner and lib names (R-16): thread-local arenas and owners and the global interner become checker- or program-owned state; print scopes become scoped borrows `perf` | ARC-003 | No `thread_local!` in compiler code; floor holds; timings recorded |
| ARC-005 | Planned | Leak and global sweep (R-16): `leak_arena.rs`, `Box::leak`, `mem::forget`, every remaining mutable static or `OnceLock` holding program state; a soak test compiles 1,000 corpus programs in one process | ARC-004 | Resident memory flat after warm-up in the soak test (bound recorded); no mutable static except constants and documented immutable tables; floor holds |
| ARC-006 | Planned | Module layout: merge the Go line-range files (`checker_p01..p35`, `relater_p1..5`, `inference_p1..2`, `flow_p1..3`, `parser_p1..5`, `binder_p1..3`) into semantic modules (symbols, types, relations, instantiation, inference, flow, expressions, calls, statements, classes, grammar, type display) by moving code unchanged; rename `goport`/`ts_goport`/`Go*` items to their roles; ownership comment per module | ARC-005 | Pure moves and renames (`git diff -M` shows moved blocks); floor holds; `rg -i goport` matches nothing in code |
| ARC-007 | Planned | Crate split along the dependency spine: core (ids, text, diagnostics catalog, errors), syntax (scanner, parser, AST), binder, checker (with type display), program (loader, resolution, options), facade (API, CLI), dev conformance harness; package names `submilli-tsc-*` unless a decision says otherwise; a cycle that blocks a split is broken by moving the shared contract to its owner, recorded | ARC-006 | Workspace builds from these crates without `[lib] path` indirection; rebuild time after a checker edit recorded; floor holds |
| ARC-008 | Planned | Go standard-library emulation to std (R-18): `gostd::{slices, errors, strconv, debug, local, runtime, backtrace}`, `GoError`, `GoUnit`/`gostring` replaced by std or typed errors; byte-offset positions keep their meaning with checked arithmetic | ARC-007 | `gostd` gone or reduced to documented items without a std equivalent; no `GoError`; floor holds |
| SAF-001 | Planned | Panic ratchet and crash corpus (D-016): `lints/` with submilli-tsc2's production `clippy.toml` and fixtures; `scripts/safety-ratchet.sh` counts restriction and `disallowed_*` hits (plus Go-emulation macros, leaks, statics, `thread_local!`, `catch_unwind`, `process::exit`) per file and lint into `lints/ratchet.tsv`; it fails on an increase, a new file with a nonzero count, or a stale count; an adversarial corpus (submilli-tsc2's shapes plus the 2026-10-24 research inputs) runs through the CLI in a child process with time and memory limits, today's crashes in `lints/known-crashes.tsv`, which may only shrink | ARC-008 | Both gates in `check.sh`; a test shows an added `unwrap()` fails; counts and crash outcomes committed and quoted in the work item |
| SAF-002 | Planned | Safety infrastructure: `InternalError` and `CompilerFailure::{Limit, Internal}` shaped as the runtime's; one `Budget` (depth, work, node and type counts; first exhaustion latches; from submilli-tsc2); keyed hash maps for source-keyed data (submilli-tsc2 D-077 or a recorded alternative); the per-program boundary (an internal error gives one diagnostic and no partial result); Go `recover` emulation (`go_recover`, `catch_unwind` around checker and printer work) becomes `Result` propagation | SAF-001 | Unit tests for budget exhaustion and the boundary; `catch_unwind` only at the API backstop; ratchet lowered; floor holds |
| SAF-003 | Planned | Scanner and parser free of panics and bounded: a parser nesting limit chosen from measured frame sizes at the documented stack (a limit that rejects a pin-accepted corpus case needs a decision with that evidence); panics, unwraps, indexing, arithmetic and casts made checked or unrepresentable; ratchet zero and inner `deny` for these modules | SAF-002 | 20,000-deep parentheses, brackets, arrows, type literals and conditional types, 1 MB tokens, invalid UTF-8 and lone surrogates end in diagnostics within budget; `known-crashes.tsv` shrinks; floor holds |
| SAF-004 | Planned | AST, factory and visitors free of panics: `NIL` handles to `Option`, the `field_panic` accessors of `ast/fields.rs` to typed matches, visitor recursion bounded | SAF-003 | Ratchet zero and `deny` for the AST modules; floor holds |
| SAF-005 | Planned | Binder and flow-graph construction free of panics and bounded: a depth budget at the binder's recursion entry, keeping the explicit binary-expression frames | SAF-004 | Ratchet zero and `deny` for the binder; deep-nesting inputs bounded; floor holds |
| SAF-006 | Planned | Program, loader and diagnostics plumbing free of panics; no `process::exit` in library code; fallible allocation where sizes come from input | SAF-005 | Ratchet zero and `deny` for these modules; floor holds |
| DIA-001 | Planned | Structured diagnostics (D-013, CD-002, `docs/diagnostics.md`): code, severity, primary span (byte range, 1-based line, UTF-16 column), the pin's message and chain unchanged, related locations, typed help (`DidYouMean`, `Candidates`, `Signature`, `Declaration`, `Rewrite { span, replacement }`, `Note`), the STC catalog; renderers for the pin's `.errors.txt` format (unchanged), rustc-style text (upstream's rules: path:line:col, excerpt, caret, help, notes) and versioned JSON; the projection onto the contract's `Diagnostic` exactly as `docs/diagnostics.md` specifies, with no field added; `submilli` mode prints types untruncated | SAF-006 | Goldens for the three renderers; floor holds (pin format byte-identical); JSON schema documented; the projection keeps every help line; CD-002 `Approved` before any code depends on it |
| PRF-000 | Planned | Profile hook table and `submilli` harness mode: place every `strict`, `model` and `relax` row of `docs/divergences.md` at a named site in the relater, flow, iteration-type, expression or declaration code, recorded in a hook table in that document; add `submilli` mode to the harness with the classification and inclusion invariant of "Gates"; reconcile the rows against the runtime spec once more and record changes as decisions | DIA-001 | Hook table complete (every row has a site or is owned by the syntax gate or a rule); `check.sh --conformance` reports both modes; the inclusion invariant is checked |
| PRF-001 | Planned | Syntax gate and feature flags: Cargo features `async`, `namespaces`, `intersections`, `generators`, `overloads`, `symbols`, `record-keys`, all off by default (D-010, D-021, operator review O-48); the gate as an AST pass in `submilli` mode for every §2 row owned here and every §3 feature, reusing submilli-tsc2's STC texts; recovery so a rejected construct gives one diagnostic, not a cascade | PRF-000 | Each owned row has a positive and a negative test with the exact diagnostic; each Cargo feature toggles its gate and, when on, the construct checks as in `pin` mode and lowering reports a runtime-support error instead of crashing; rows marked Done |
| INT-001 | Planned | Runtime contract crate and API facade (D-006, D-022): a contract crate mirroring upstream's (`~/git/submilli-public` at a pinned commit) `TypedAst`, `Type`, `PackageDeclaration`, `Diagnostic`, `CompileError`, `CompilerFailure`, `Span`, `FileId`, `Shape`, `TypeInfoTable` and the other carried types, field for field and name for name, with a provenance file recording each mirrored upstream file and its blob hash; the facade exposes upstream's front-end entry points (`parse_script`, `typecheck_checked`, `typecheck_to_typed_ast`, `infer`, `infer_with_transitive_checked`, `infer_package_checked`, `check_declaration_types`) with upstream's signatures except approved rows of `docs/contract-divergences.md` (CD-001 proposed); the compile runs on a thread with a documented stack size, behind a `catch_unwind` backstop that reports `Internal` (any caught panic fails the tests); a dev-only parity crate depends on upstream and converts every mirrored type to and from upstream's with exhaustive destructuring, so an added, removed or renamed field fails to compile | PRF-001 | No product crate depends on submilli-public; the parity crate builds and its conversions round-trip; `scripts/check.sh` gains a `contract` stage that fails when a mirrored upstream file's blob hash differs from the provenance file at the pin; a script and a two-module package check through the facade in `submilli` mode against stub declarations; every difference from upstream is an `Approved` row (the issue stops `Blocked` on a `Proposed` one) |
| INT-002 | Planned | Global scope from `PackageDeclaration`s (D-009): spike and decision, then `submilli:prelude`, host, internal and stdlib declarations, dependencies and transitive packages; checker-required globals from an internal file user code cannot name; `submilli` mode never loads `lib.*.d.ts`, and the product binary no longer embeds them (they move to the dev harness, D-025); the `absent-globals`, `curated-prelude` and library-subset rows | INT-001 | A script using `console`, `Math`, `Map`, `Temporal`, `JSON` and a stdlib import checks against the runtime's real declarations; every prelude and stdlib symbol round-trips (declaration → checker → runtime `Type`); rows marked Done |
| INT-003 | Planned | Submilli module resolution (R-15, §10): relative imports by `ModulePath`, bare specifiers as exact package-map entries, entry visibility, type-only transitive packages, test visibility (D-017), cycle rejection, the §10 relaxations; delete Node resolution, or keep it in the dev harness if more configurations depend on it than a recorded threshold (decision with the count) | INT-002 | A test per §10 row; floor holds except the listed `node-resolution` configurations |
| INT-004 | Planned | Typed-AST recording and first lowering: record each expression's type, symbol, resolved signature, narrowed and contextual type while checking (no re-query), in a checker-owned side table; lower literals, locals, globals, functions, calls (`Call`, `CallClosure`, `MethodCall` with interface identity, `IntrinsicCall`), `if`, `while` and `return` to the contract's `TypedAst` with mangled names; a validator for the produced tree | INT-003 | For 30 scripts of this subset, the parity crate converts our `TypedAst` to upstream's, upstream's `capture`, `desugar` and `codegen` accept it, and the Wasm prints the same output as upstream's own compile; our `TypedAst` equals upstream's for the same source, or each difference is an `Approved` row of `docs/contract-divergences.md` |
| INT-005 | Planned | Type lowering: checker types to the runtime's `Type` (literals, canonical unions, objects and shapes, arrays, tuples, readonly, functions, interfaces and classes by mangled name, enums, aliases, generics and `GenericCall` type arguments, `Unknown`, `Never`); normalization of aliases, object intersections and type operators at executable uses (operator review O-50, O-51); a sound use the existing `Type` cannot express needs the TypedAst extension of CD-004, proposed here with its exact shape and used only after approval | INT-004 | A lowering test per `Type` variant; every prelude and stdlib type lowers; `TypeInfoTable`s from our shapes equal the runtime's on the test scripts |
| INT-006 | Planned | Full lowering: classes (constructors, guarded fields, accessors, statics, `super`), object literals in canonical layout, optional chains, narrowing (`Narrowed`, `NarrowRegion`, `ReferencePath`, `CastInfo`), casts with `Cast.check`, templates to concatenation, destructuring, defaults spliced and rest packed, loop and `for-of` kinds, `switch` with exhaustiveness, `try` with typed catches, and every side table of `docs/runtime-contract.md` §2.1; plus the constructs the operator's review allowed through lowering (`docs/divergences.md` rows marked Dropped with an INT-006 owner: prefix updates, comma, spread arguments, `for-in`, nested destructuring, computed methods, `satisfies`, `export *`, `+` with strings, `unknown` conditions, `abstract`/`protected`/statics/`#private`/`this` types, interface merging) | INT-005 | Upstream's TypeScript suite (`crates/conformance/typescript`, 548 cases) compiles through our front end and, via the parity crate, upstream's back end; run output equals upstream's own for every case both accept; every difference in the produced `TypedAst` is an `Approved` contract row, and every difference in acceptance a `docs/divergences.md` row |
| INT-007 | Planned | `PackageDeclaration` export: values and types of the root module, `runtime_types` of every module, `runtime_generics`, shapes, doc comments, `check_type_limits` | INT-006 | Our declaration equals upstream's for its test packages, except `Approved` contract rows; a dependent package compiles and links against it through the parity crate |
| INT-008 | Planned | Submilli rules (§13, D-022): port upstream's rule passes (`typechecker/rules/`) over the contract's `TypedAst`, keeping their wording and order, except capability consistency and security check discipline, which stay in submilli-runtime and run on our `TypedAst` (operator review O-104, O-105); the rules this checker reports itself (unreachable code as an error, entry visibility) stay in the checker | INT-007 | A positive and a negative test per §13 row; on upstream's rule tests and test packages our rules give the same diagnostics as upstream's, and upstream's capability derivation and authority analysis, run on our output through the parity crate, give the same results; rows marked Done |
| PRF-002 | Planned | Declarations and initialization (§4) and suppression directives (§8): required initializer, definite-assignment assertions, the `any` ban, no evolving `any`, required annotations (help prints the inferred annotation), `void` positions, inert suppression directives with a warning | INT-008 | A test per row; rows marked Done; `submilli` corpus counts in the work item |
| PRF-003 | Planned | Operators, equality and conditions (§5): `==` rules, `+` without coercion, relational and unary operand types, `unknown` conditions, homogeneous array literals, literal-typed updates, `throw` of `Error` only | PRF-002 | A test per row; rows marked Done |
| PRF-004 | Planned | Relation hooks (§6 and `index-variance`): each a named hook in the relater that only turns true into false; `optional-member-width` re-evaluated with `exactOptionalPropertyTypes` off `perf` | PRF-003 | A test per hook; the inclusion invariant holds on the whole corpus; relation-heavy timing within a recorded bound |
| PRF-005 | Planned | Narrowing restrictions (§7) as a post-pass comparing the pin's narrowed type at each read with the rule's; the flow walk untouched `perf` | PRF-004 | A test per rule; a 3,000-step narrowing chain bounded; timings recorded |
| PRF-006 | Planned | Assertions, casts and predicates (§8): runtime-checked casts with `Cast.check` plans, rejected cast targets, unsound assertions, `x!` as a runtime check, user predicates checked statically | PRF-005 | A test per row; lowering of casts verified through the runtime's codegen |
| PRF-007 | Planned | Indexing, records and arrays (§9): `array-index-type` and `record-read-undefined` (the `model` rows, each with its decision), dynamic object index, `Record` key normalization, string-only index keys, tuple index writes | PRF-006 | A test per row; the `model` rows' effect on `pin` diagnostics counted and explained |
| PRF-008 | Planned | Classes, interfaces and modules (§2 class and module rows, `this-outside-class`, `static-field-init`, `to-string-shape`): class placement and forms, interface merging, default exports, `export *`, side-effect imports | PRF-007 | A test per row; rows marked Done |
| PRF-009 | Planned | Runtime-semantic modeling and the prelude rules: the named iterator protocol, typed multiple catch clauses (a parser extension with its own grammar tests), `catch` binding `Error`, product intrinsics, host generics, regular-expression features, prototype mutation | PRF-008 | A test per row; `for-of` over a user `Iterable<T>` and a typed multi-catch lower and run through the runtime |
| PRF-010 | Planned | Profile closure: the whole corpus in `submilli` mode, every configuration classified, the inclusion invariant holding; the runtime suite's by-design rejections (its `.divergences` "ours rejects, tsc accepts" lines and by-design `.triage` reasons) reproduced or each difference decided | PRF-009 | Classification report committed; zero unexplained `submilli` failures; runtime-suite parity table committed |
| DIA-002 | Planned | Member and name hints: TS2339 and TS2551 list the receiver's members grouped and ranked by similarity (capped, with the total) and lift the receiver's declaration; TS2304 and TS2552 list in-scope candidates; TS2305 and TS2724 list the module's exports; an unknown package lists the loaded packages; facts captured where the diagnostic is made | PRF-010 | Goldens per code; the probe in `docs/diagnostics.md` gives the documented output |
| DIA-003 | Planned | Call and assignment hints: TS2554, TS2555, TS2345 and TS2769 show the callee's signature with parameter names and doc summaries and name the failing argument; TS2322, TS2741 and TS2739 add a field-level diff; TS2532, TS18048 and TS2531 offer the non-null, fallback and guard rewrites naming the expression | DIA-002 | Goldens per code |
| DIA-004 | Planned | Profile repair hints: every STC diagnostic carries a concrete `Rewrite` for the code at hand and a link to its `docs/divergences.md` row; `runtime-gap` rejections say what to write instead | DIA-003 | A golden per STC code with its rewrite |
| DIA-005 | Planned | LLM evaluation set: at least 60 common mistakes (the probe, the runtime's diagnostic snapshots and `expect-error` fixtures) with goldens; a check that every error has a location, an excerpt and at least one actionable help; comparison with the runtime's current messages | DIA-004 | Set and check in `check.sh`; comparison table in the work item |
| SAF-007 | Planned | Checker state and types free of panics: the 340-field `Checker` into owned sub-structs; `TypeId`, `SymbolId`, `SignatureId` `NIL` handles and dummy slot 0 to `Option` and checked arenas; panicking `as_*` type accessors to matches; `LinkStore` access checked | DIA-005 | Ratchet zero and `deny` for these modules; floor holds |
| SAF-008 | Planned | Symbols, declarations, name resolution and the `getTypeOfSymbol` family free of panics and bounded | SAF-007 | Ratchet zero and `deny`; resolution-cycle inputs bounded; floor holds |
| SAF-009 | Planned | Relations free of panics and bounded: the pin's depth and overflow limits kept, a budget at the shared entry for the rest `perf` | SAF-008 | Ratchet zero and `deny`; adversarial relation inputs bounded; floor holds; timings recorded |
| SAF-010 | Planned | Instantiation, mappers and inference free of panics and bounded (the pin's 100 depth and 5M count kept) `perf` | SAF-009 | As SAF-009 |
| SAF-011 | Planned | Flow analysis free of panics and bounded (the pin's 2,000-frame limit kept) | SAF-010 | Ratchet zero and `deny`; deep `if` nesting and long narrowing chains bounded; floor holds |
| SAF-012 | Planned | Expressions and call resolution free of panics and bounded; work budgets for the cubic nested-array and optional-chain inputs | SAF-011 | Ratchet zero and `deny`; the two cubic inputs end within budget; floor holds |
| SAF-013 | Planned | Statements, classes, grammar checks and remaining checker modules free of panics and bounded | SAF-012 | Ratchet zero and `deny` for the whole checker; floor holds |
| SAF-014 | Planned | Type display free of panics (D-004): NodeBuilder and printer, their `Rc<RefCell>` state (130 `borrow_mut`) as owned state, print scopes as borrows, recursion bounded | SAF-013 | Ratchet zero and `deny`; deeply nested and recursive types print within budget; floor holds |
| INT-009 | Planned | Runtime integration proof: in a scratch checkout of submilli-public, switch `compile.rs` (scripts and packages) to this compiler behind a feature, run upstream's test suites and conformance, and list what upstream would need to adopt each `Approved` contract row and the D24 spec fixes | SAF-014 | Report committed with suite counts; each difference is a language row in `docs/divergences.md`, an `Approved` contract row, an entry in `docs/issues.md` or an item on the adoption list |
| EXT-001 | Planned | Cargo-feature language extensions (`docs/divergences.md` §3): for each feature whose runtime support exists, propose its exact `TypedAst` extension as its own contract row (CD-008), and after approval implement the extension (compiled only with the feature), the lowering and the tests in both modes; a feature without runtime support stays gated and its row says so | INT-009 | Per feature: approved contract row, lowering accepted by the runtime's codegen built with the extension, tests with the feature on and off; the default build's contract unchanged |
| HRD-001 | Planned | Fuzzing: submilli-tsc2's process-isolated stable fuzzer over parse, bind and check in `submilli` mode; 30 s in `check.sh`, longer runs documented; each crash becomes a regression test | EXT-001 | Fuzzer in `check.sh`; a one-hour run clean, logged in the work item |
| HRD-002 | Planned | Budgets and adversarial closure: every adversarial shape ends within node, depth, type, instantiation, work and memory budgets as `CompilerFailure::Limit`, configurable only downward `perf` | HRD-001 | `lints/known-crashes.tsv` empty; each budget has a test at its edge |
| HRD-003 | Planned | Production lint gate: the ratchet empty; the workspace deny set and submilli-tsc2's production `clippy.toml` with fixtures enforced on every production crate | HRD-002 | `lints/ratchet.tsv` removed; the gate's self-tests pass; `check.sh` runs the gate |
| HRD-004 | Planned | Determinism and isolation: byte-identical diagnostics and `TypedAst` across runs, input orders and processes; 10,000 sequential compiles with flat memory; concurrent compiles on separate threads independent | HRD-003 | Tests in `check.sh` (the soak test with a shorter count) |
| HRD-005 | Planned | Performance: corpus time, the runtime's suites and real Submilli packages compared with the runtime's current compiler; doubling-ratio scaling tests for parse, bind and check `perf` | HRD-004 | Benchmarks committed with ratios and ceilings |
| CLN-001 | Planned | Provenance markers (D-014): `// Go:` markers become one `tsgo:` reference per function without line numbers; `// PORT` notes about removed Go emulation deleted; `docs/upstream.md` explains how to port a later TypeScript change | HRD-005 | `rg '// Go:'` matches nothing; floor holds |
| CLN-002 | Planned | Non-strict option branches (R-19, D-019): per option, the corpus configurations its removal reclassifies; remove the options decided | CLN-001 | Decision per option with the count; floor holds except the recorded `option:<name>` exclusions |
| CLN-003 | Planned | Documentation: `docs/architecture.md` final, README, an LLM-facing language reference generated from `docs/divergences.md` | CLN-002 | Documents reviewed; the reference regenerates from the list without manual edits |
