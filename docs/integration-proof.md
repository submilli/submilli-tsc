# Runtime integration proof (INT-009)

Upstream's own suites and conformance run with this compiler as the
engine's front end, the engine's analyses compared on both trees over
upstream's curated packages, and what upstream would need to adopt. Run on
2026-12-08 against upstream at `19268bf96cd6f791624fb1f45351f857338472d6`,
and, for what SUB-2692, SUB-2693 and SUB-2695 changed, on 2026-12-23 at
`e319ffe731a7b10b8926f81026bc2ab359ed943f`, the contract pin until INT-160 (§ "Since the
re-pin to `e319ffe7`"). The tables below are the first run's.

## How it ran (D-772)

`scripts/integration-proof.sh setup` exports upstream at the pin into a
scratch directory (never `~/git/submilli-public`). It adds the engine
feature `tsc-front-end`, under which `EngineFrontEnd`'s `parse_script` and
`check_package` call `submilli_tsc::TscFrontEnd`, so every caller of
upstream's compiles through this compiler: its tests, CLI, package
builder and server. Under the feature, the engine's
`typecheck_to_typed_ast` and `typecheck_package_to_typed_ast`, which
upstream's tests and its TypeScript conformance call, go through
`EngineFrontEnd` too, then the engine's `check_script_submilli` and
`check_package_submilli`, as `check_and_lower` does. Upstream's own unit
tests of its front end (`cfg(test)` helpers over its parsed script) still
test its front end: they take no other. `scripts/integration-proof.sh run <engine|tsc>
<suite>` runs a suite in either configuration, and `summary` prints a
log's counts. The suites are upstream's CI's:

| Suite | Command (in the scratch checkout) |
|---|---|
| `workspace` | `SUBMILLI_SKIP_HTTP_TESTS=1 SUBMILLI_FULL_TEST=1 cargo test --workspace --no-fail-fast` |
| `typescript` | `SUBMILLI_TEST_NIGHTLY_ONLY=1 cargo test -p conformance --test typescript` |
| `ecma262` | `SUBMILLI_TEST_NIGHTLY_ONLY=1 cargo test -p conformance --test conformance` |
| `packages` | `submilli build publish-local` of the two packages with required settings, then `submilli build test --skip-network` |

Two diagnostic passes show what a first failure or the runner hides.
Their counts are kept apart from the suites':
- `ecma262-behind` runs `ecma262` with upstream's harness's one
  `catch (e: Error)` written `catch`.
- `packages-each` runs `build test -p` one package at a time.

A third, `typescript-narrowed`, ran `typescript` with the runner reading a
read's narrowed type: it skipped the slot load that a per-read `Narrowed`
(D-305) shares its span with, as it skips a parameter's input. A type
line it no longer gave is `runner-narrowed`; one where it still
differed at that line and name takes the class of what it gave there.
Upstream's runner does so itself since SUB-2693, and the pass is gone.

A difference is a test that passes in `engine` and fails in `tsc`. The
`engine` configuration passes every suite, so every `tsc` failure below
is a difference. The counts take each binary's last `test result` line,
since some tests run their own binary in a child that prints its own.

PRF-012 (2026-12-09) built the rows upstream's suites need first:
several `catch` clauses with an `Error` class each (`typed-multi-catch`),
an unannotated catch variable of type `Error` (`catch-binding-error`), a
`throw` of an `Error` only (`throw-error-only`, STC0043) and the named
iterator protocol (`named-iterator-protocol`). It re-ran `workspace`,
`ecma262`, `ecma262-behind`, `packages-each` and `typescript` in the
`tsc` configuration; the counts below are that run's, with INT-009's
where they changed. Before it, two test binaries of the `workspace` run
(`embedding_wiring`, `llm_wiring`, 20 tests) had no result line: their
scripts write `catch (e: Error)`, so 8 of their tests failed to compile
and 3 waited forever on a script that did not compile. Both now pass.

The counts are those of the compiler with this issue's three lowering
fixes (§ "Fixed in INT-009"). The run before them, made before the
engine's `typecheck_*` functions went through ours, failed three more
fixtures and the same workspace tests as the run after them with that
routing.

## Since the re-pin to `e319ffe7` (INT-150)

The `tsc` configuration of `typescript`, `packages-each` and `workspace` run
again on 2026-12-23. The rows of PRF-013 to PRF-029 landed since the first
run, so the counts of `workspace` and its fixtures move with them too; those
failures were not classed again here: since INT-156 the gate holds each fixture
to its line of `conformance/upstream/ledger.tsv`, whose reasons
`docs/profile-closure.md` sums (PRF-010).

- **SUB-2693** (the TypeScript conformance runner): its baselines are the
  pin's TypeScript's under this compiler's fixed options, its types are
  compared as types, and it reads a `Narrowed` and a held chain's parts. Of
  24,984 types compared 385 differ (24,429 and 1,623 before); 10 of `tsc`'s
  error lines agree with none of ours (189), and 996 of ours are not
  `tsc`'s (774: the rules of the profile report more). 38 of 40 tests pass:
  `typescript_baselines` fails on those lines, and
  `syntax_and_named_gaps_lack_support_and_other_errors_do_not` on `any`,
  which upstream names a gap and ours rejects with a rule. The classes
  `runner-narrowed`, `runner-held-chain`, `runner-same-span`,
  `runner-support`, `case-options`, `baseline-version`, `baseline-target`
  and the text half of `type-rendering` were the runner's, and their
  adoption is done.
- **SUB-2692** (the curated packages): no package imports `delete` or uses
  `in` on `unknown`. Behind those forms `gmail`, `google-calendar` and
  `google-drive` pass an interface's value at a type of an index signature,
  TypeScript's TS2345 (I-671), and `github` and `notion` stop at row
  `path-narrowing-across-calls`. Of the 27 packages 11 compile, and every
  one of their 151 tests passes; the other 16 stop at the rows of PRF-020
  and PRF-025 (I-801, `path-narrowing-across-calls`) and at I-671, each
  line in `curated-outcomes.tsv`. (PRF-034 built the row as amended by D-1015: no
  package stops at `path-narrowing-across-calls` now.)
- **SUB-2695** (the `js-*` fixtures): each states JavaScript's result now.
  Four of the eight pass (`issue_2484_private_field_in_and_json`,
  `static_mutable_inherited_write`, `static_mutable_postfix`,
  `optional_present_null`); three no longer reach the run, as rules built
  since reject them (`field_redeclared_narrowing_write_throws`,
  `object_spread_integration`, `in_accessors`), and
  `static_mutable_cross_package` runs a package's static on a script's
  subclass, a planned refusal then, which passes since INT-138. The classes
  `js-*` are empty.
- `workspace`: 6,797 passed, 179 failed. Upstream's fixtures: 1,940 of
  3,153 pass, 1,213 fail.

## Suite counts

| Suite | `engine` | `tsc` |
|---|---|---|
| `workspace` (140 test binaries) | 6,911 passed, 0 failed, 247 ignored | 6,767 passed, 160 failed, 247 ignored: 151 distinct tests, the 148 of the class table below, the fixtures test, and two `playground` timing tests (`a_claude_code_chat_takes_one_message_at_a_time_and_stops_when_its_caller_does`, `a_start_message_that_does_not_fit_stops_the_message_at_once`) that failed at a load of 27 and pass when re-run at 10. INT-009: 138 binaries, 6,556 passed, 335 failed; the 2 stopped binaries' 20 tests: 9 passed, 8 failed, 3 hang |
| upstream's fixtures (the `fixtures` test of `workspace`) | 3,137 of 3,137 pass | 2,006 pass, 1,131 fail (INT-009: 1,371; INT-142: 1,370) |
| `typescript` (upstream's TypeScript conformance, 995 cases) | 34 of 34 tests pass; 28,264 of 53,568 `tsc` types compared, 1,432 differ; 177 `tsc` error lines none of the engine's agrees with, 888 of its that `tsc` does not share (all as committed) | 29 of 34 pass; 24,429 compared, 1,623 differ; 189 and 774 error lines. 587 cases' `.divergences` differ from the committed files (3,622 failure lines with the `.triage` checks); the other 408 diverge as upstream's front end does. INT-009: 24,456 compared, 1,618 differ, 187 and 743 error lines, 589 cases. With `typescript-narrowed` (INT-009's run): 649 differ, and two of the three failing `entries_*` tests pass. The lines and their classes are below (§ "The TypeScript conformance") |
| `ecma262` (upstream's ECMA-262 conformance, 714 cases) | 714 of 714 hold (690 pass, 24 are known gaps that fail as expected) | 700 hold (676 pass, the 24 known gaps), 14 fail: 10 `wording` (TypeScript reports the error, in its own words), 2 `Object.assign` (I-043), 1 `upstream-rejects` (`1n < 1`, which TypeScript accepts) and 1 `JSON.stringify(undefined)` (O-126). `ecma262-behind` fails the same 14: the harness's `catch (e: Error)` compiles, so the pass changes nothing. INT-009: 690 failed on the harness's typed catch (TS1196), and behind it 29, 15 of them cases that write `catch (e: Error)` themselves |
| `packages` (27 packages) | 391 tests pass in 60 files | stops at the first package that does not compile: `google-calendar` imports `delete` (I-671). One package at a time (`packages-each`): 21 packages compile, and every one of their 317 tests passes. 6 packages do not compile: I-671 (5: `google-calendar`, `gmail`, `google-drive` and `github` import `delete`, and `notion` uses `in` on `unknown`) and I-307 (`google-sheets`, upstream's codegen). INT-009: 18 compiled, 234 of their 276 tests passed; 7 test files and README examples and 3 packages (`google-docs`, `posthog`, `browserbase-stagehand`) failed on the forms PRF-012 builds |
| curated comparison (`tests/rules/curated.rs`, 27 packages) | — | 125 differences, each a line of `curated-outcomes.tsv` with its cause (INT-009: 83) |

## The differences, by class

Every difference is a row of `docs/integration-proof-failures.tsv`
(suite, binary or package, test, class). The workspace and fixture
classes and their records follow. ECMA-262 and the packages are counted
in the table above.

| Class | Workspace tests | Fixtures | Record |
|---|---|---|---|
| `wording`: the expected message is upstream's wording, ours is TypeScript's (and upstream's hints) | 35 | 701 | CD-002 (Approved): ported checks keep TypeScript's text. Adoption (SUB-2691, deferred upstream until DIA-005 and PRF-010): upstream's tests and fixtures match TypeScript's text plus the facts and repairs in `help` and `notes` (CD-002 adds no code to `Diagnostic`); DIA-001 to DIA-005 add the hints and close the parity table. Since PRF-012 the class holds the `expect-error` fixtures of rows `catch-binding-error` and `throw-error-only`, which upstream words its own way (`expected \`Error\`, got \`number\``, where ours gives TS2322 for the binding's write) |
| `diagnostic-count`: an `expect-error` fixture's count differs (TypeScript reports its own set of errors) | — | 44 | CD-002; adoption as above |
| `upstream-rejects`: an `expect-error` fixture TypeScript accepts | 1 | 125 | D-173: TypeScript is the target. Each has its row or its dropped row in `conformance/upstream/ledger.tsv` (`docs/profile-closure.md` §3). Adoption: upstream's fixtures restated in TypeScript's terms |
| `planned:<row>`: a test or `expect-error` fixture whose rule is a `Planned` row of ours, which TypeScript's check lacks until its PRF row builds it | 2 | 47 | rows `user-predicates` (11), `narrowing-across-calls` (8), `setter-only-read` (6), `regex-features` (6), `tuple-mutators` (3), `host-generics` (2 tests, 2 fixtures; O-98, I-677), `generic-limits`, `cast-targets` (2 each), `update-write-soundness`, `unary-numeric`, `static-field-init`, `rest-and-overrides`, `relational-same-type`, `method-parameter-variance`, `cast-erased` (1 each) |
| `ts-rejects`: TypeScript rejects the program (TS2352, TS2367, TS2415, TS2417, TS2612, TS2677, …) | 18 | 51 | D-173. Adoption: upstream's tests and fixtures rewritten in TypeScript |
| `not-lowered`: STC0025 (a fixture whose only error is a refusal counts here, not as `wording`) | 29 | 80 | row `not-lowered`; each refusal names its owner row |
| `unreachable-code`, `missing-return` | 5 | 12 | rows `unreachable-code`, `missing-return` (INT-008, D-763) |
| `prelude-signatures` | — | 17 | I-070 (adoption: the prelude declares TypeScript's signatures) |
| `global-scope`: a name or member the prelude lacks or declares otherwise (`Array.from` of a `Set`, `Object.values`, `JSON.parse`'s reviver, a `RegExp` match's groups) | — | 9 | rows `absent-globals`, `curated-prelude` (D-025, O-113); I-070 |
| `submilli-rules`: a Submilli rule of ours reports (accessor halves, `console` writes, generic conversions) | 3 | 4 | rows `accessor-half`, `built-in-method-writes`, `generic-value-conversions` (operator-approved); CD-002 for the wording |
| `i671-dialect`: a reserved word imported, `in` of `unknown` | 4 | 3 | I-671 |
| `syntax-stops`: a test that checks past a syntax error | 1 | — | D-235: a script with a syntax error has no tree. Adoption: tests of checking past a syntax error run on upstream's front end |
| `hand-built`: a declaration or tree built or edited by hand, which a front end never gives | 16 | — | D-763, D-752 |
| `engine-limits`: the engine's own arenas, allocators, lexer, depth and type-size limits | 20 | — | D-167 (our limits are our own: `crates/submilli-tsc/tests/` and the parity crate's `limits`). Adoption: tests of upstream's front-end limits run on its front end |
| `codegen-shape`: the shape of upstream's own tree or codegen (a postfix node a test edits, a literal's type, the runner's source coverage) | 7 | — | D-167 |
| `runner-narrowed`: the runner's test reads a per-read `Narrowed`'s slot load | 2 | — | D-305; adoption (§ "The TypeScript conformance") |
| `type-only-class`, `I-665` | 3 | — | D-763's `TYPE_ONLY_EXPORT` (TypeScript exports no value of an `export type` class; adoption: upstream's tests expect none); I-665 |
| `type-rendering`: a type in a message, printed from the contract's `Type` | — | 1 | D-167 (§ "The TypeScript conformance") |
| `finalizers`: a finalizer's value type upstream's rule refuses, which TypeScript accepts | 1 | — | row `finalizers` (not in this compiler, D-125); adoption: the rule runs on the `TypedAst` |
| `to-string-shape` | 1 | — | row `to-string-shape` |
| runs: `json-stringify-undefined` | — | 12 | O-126 (D-198) |
| runs: `and-falsy-operand`, `checked-as` | — | 3 | rows `and-falsy-operand` (built by PRF-016, D-888: `generics/type_parameter_presence_narrowing.ts` runs through this compiler and the back end at the pin since; the count is re-measured at the proof's next run), `checked-as` (O-40: the test admits what TypeScript's assignability admits; `interface_primitive_truthiness.ts`'s cast of a function to a weak type, TS2559, D-785) |
| runs: `plus-object-operand`, `fixed-function-at-rest-type` | — | 3 | I-188 (SUB-2376), I-219 (SUB-1828): back-end defects, fixed at `8f37a4b9` and `9552962d`; the count is re-measured at the proof's next run |
| runs: `I-559`, `I-684` | — | 7 | INT-098 (I-559: runs, closed); INT-143 (I-684, a `?.` of a type parameter's read that may miss: fixed; the count is re-measured at the proof's next run) |
| runs: `I-714`, `I-715` (PRF-012) | — | 2 | a `?.` read stored at a narrower declared type failed the validator (I-714, at the base too; fixed in INT-144, D-805); a missing element read on a held `?.` receiver names no receiver (I-715, INT-146, D-802; fixed in INT-146, D-816, for a receiver that is a constant reference, as the fixture's `const maybe` is; the count is re-measured at the proof's next run) |
| runs and checks found by the review: `I-030`, `I-681` | — | 2 | I-030; I-681 (the pin's TS7031, row `binding-hole-implicit-any`) |
| runs: `js-declared-field`, `js-static-field`, `js-spread-of-cast`, `js-narrowed-guard`: our run gives JavaScript's result, the fixture asserts upstream's own | — | 8 | adoption: upstream's runtime keeps a declared field (`useDefineForClassFields`), a subclass's own static, a spread of the value the cast holds, and a guard of the declared type only |

Workspace: 148. Fixtures: 1,131. INT-009 counted 345 and 1,371, and
INT-142 342 and 1,370. PRF-012's re-run removed the classes
`prf009-catch` (165 tests, 231 fixtures), `prf009-iterator` (24, 51) and
`hang` (3), and `planned:catch-binding-error` and
`planned:throw-error-only`. Of the 1,370 fixtures, 239 pass; 48 that
failed on a catch or an iterator now fail further on, each restated in
its class above; and none fails that passed before. Of the workspace's
194 gone, 161 were catch forms, 23 iterator forms, 3 the hangs, 5
`wording`, 1 `engine-limits` and 1 `i671-dialect`; 5 restated
(`package_policy`'s to `i671-dialect`, 2 of `submilli_engine` to
`ts-rejects`, 2 of `typed_value_codegen` to `not-lowered`).

## The TypeScript conformance

Upstream's runner checks 995 of TypeScript's cases, ported by hand, and
compares our types and errors with baselines that `tsc` 5.9.3 wrote, with
`strict`, target ES2020 and lib `es2020` and `dom`, and the case's own
boolean options (`crates/conformance/typescript-baselines`). Ours is the
pin, TypeScript 7.1, in `submilli` mode: the newest target, the runtime's
prelude as the global scope, fixed options. So a line differs where the
two `tsc`s or the two configurations differ, as well as where our tree
does. The pin's own measure of our tree is the `typed` stage (INT-028):
the pin's corpus against the pin's `.types`, every divergence triaged.

Each distinct line of the 587 cases whose `.divergences` differ is a
`typescript` row of `docs/integration-proof-failures.tsv`: 1,466 type
lines and 960 error lines. "Shared" counts the lines upstream's front end
gives too, in INT-009's run. PRF-012's re-run added 50 lines and removed
14, and the counts below include them. Of the 50: 43 are its rows
(`throw-error-only` and `catch-binding-error` below); 4 of
`controlFlowOptionalChain` and `typeParametersAvailableInNestedScope2`
come from INT-140 to INT-142, which landed after INT-009's run (a held
chain part, and a type parameter no longer renamed); 3 are a catch
variable's slot load of type `Error`, where it was `unknown`
(`runner-narrowed`). Of the 14 removed, 8 were such slot loads of
`unknown` and `"a"`, 5 renamed type parameters, and 1 a refusal of
`this` that STC0043's error at the same `throw` now covers.

| Class | Lines (shared) | Record |
|---|---|---|
| `runner-narrowed`: the runner keeps the first reference at a span; in a per-read `Narrowed` (D-305) that is the slot load, of the declared type. `typescript-narrowed` gives the narrowed type at each | 957 types (37) | D-305; adoption: the runner skips a `Narrowed`'s same-span `source`, as it skips a parameter's input |
| `type-rendering`: the same type, printed from the contract's `Type` (no parameter names, renamed type parameters, quoted numeric keys; and, of I-683's lines, INT-142: an alias by its body (`Record`, `NonNullable`, `NoInfer`, a union alias), `keyof` and a computed key by the keys they stand for, `typeof E` by the enum object's members, `this` by the class it stands for, which the contract has no type of, an intersection with a union distributed, and a union member another member holds dropped by the contract's `Type::union`, `T \| (T & { s: string })` as `T`; and a property access's receiver the pin's `.types` prints at its type parameter's constraint, which the tree keeps at the type parameter, as `keyofAndIndexedAccess2`'s `param`, the same value) | 175 types (79; 13 of them where `typescript-narrowed` still differs: the slot load's text is the declared type, and the narrowed type the narrowed pass gives prints otherwise than the pin's, as `discriminatedUnionTypes4`'s `animal` at `{ meow: string; type: "cat" }`, `unknownControlFlow` lines 102, 108 and 270 and `controlFlowGenericTypes` line 23, so the rule above classes them by that type) | D-167; adoption: the runner compares the types, not their text |
| `any-unknown`: `tsc` writes `any`, our tree `unknown` | 62 types (35) | rows `no-evolving-any` (O-05), `any-ban` (PRF-002) |
| `runner-held-chain`: a part of an optional chain, whose held parts (D-403) share the receiver's text with a part of another type | 70 types | D-403; adoption: the runner pairs a chain by its parts |
| `error-line`: our type is `<error>` where an error of ours in the case (a refusal, a name the prelude lacks) poisons the value | 53 types (18) | the error lines' classes |
| `case-options`: the case sets `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes` or `noImplicitAny: false`, which the baselines read and `submilli` mode's fixed options do not | 47 types, 25 errors (62) | D-002 (`submilli` mode's options are fixed); adoption: baselines with `submilli` mode's options |
| `baseline-version`: the pin gives our type or error where `tsc` 5.9.3 does not (`Map<string, number>` in `for-of39`, TS2300 on both duplicates) | 7 types, 3 errors | adoption: baselines from the pin |
| `runner-same-span` (INT-142): the runner pairs the text with another node of our tree at its span: a template's or a `+`'s string conversion, a `case` comparison, a spread's or a literal's key, the `undefined` an optional field starts as, a pattern's source, a view of a read | 46 types (3) | adoption: the runner pairs a text with the node of the expression it names, skipping the lowering's same-span conversions, comparisons, keys and views, as it skips a parameter's input |
| `uninitialized-slot` (INT-142): the slot of a `let` with no initializer holds `undefined` until written, so the tree types it `T \| undefined` where `tsc` types the binding `T` | 4 types (4) | D-360 (upstream's own `insert_uninitialized`); the `typed` stage views it as TypeScript's type (INT-028); adoption: the runner does the same |
| `I-614` (INT-142): a parameter's default in a function with an error (TS17009 of `this` before `super`, a parameter property's default): the slot's `T \| undefined` | 4 types | I-614, closed by INT-127: the function is left out of the tree for its error, so `parameter_initializations`, which lists the tree's, does not name the default (`conformance/upstream/ledger.tsv`: `class runner-same-span`); adoption: the runner takes `x === undefined ? <default> : x` at the parameter for its default, as the `typed` stage does |
| `not-lowered`: STC0025 | 434 errors | row `not-lowered`; each refusal names its owner row |
| `runner-support`: both reject the line with TypeScript's own message (TS6188, TS17006, TS1121, …), which the runner counts as a syntax gap because upstream's parser gives the same text | 266 errors (133 lines each side) | adoption: the runner judges support by the diagnostic, not by upstream's parser |
| `global-scope`: a name or member the prelude lacks or declares otherwise (`Intl`, `SharedArrayBuffer`, `window`, `Object.values`, `JSON.parse`, `Array.from`, `IArguments`, `Symbol()`); of I-683's lines, INT-142: the types that follow (`Object.values` and `Object.entries` of `unknown[]`, a `RegExp` group of `string \| undefined`, an `Intl` call's argument of no contextual type) | 32 types (2), 102 errors (4) | rows `absent-globals`, `curated-prelude` (D-025, O-113); I-070 |
| `unreachable-code`, `missing-return`, `no-fallthrough` | 58 errors | rows `unreachable-code`, `missing-return`, `no-fallthrough` |
| `exhaustive-switch`, `super-call-value` | 9 errors (3) | rows `exhaustive-switch` (the engine's rule on our tree, D-763), `super-call-value` (O-152) |
| `syntax-stops`: `tsc` reports a semantic error in a case with a syntax error | 19 errors | D-235: a script with a syntax error has no tree; adoption: no semantic expectation in a case with a syntax error |
| `throw-error-only` (PRF-012): a `throw` of no `Error` class, STC0043 "expected `Error`, got `T`" | 28 errors | row `throw-error-only` (O-19) |
| `catch-binding-error` (PRF-012): an unannotated catch variable is the global `Error`'s instance where `tsc` gives `unknown`; with it, `typeof e === "string"` narrows to `never`, `e = 1` is TS2322, and TS18046 is not reported | 9 types, 5 errors | row `catch-binding-error` (O-19) |
| `baseline-target`: TS2376, TS2401 and the use-before-initialization and redeclared-property checks follow `useDefineForClassFields`, false at ES2020 and true at the newest target | 11 errors (5) | D-025, D-049 (the newest language level); adoption: baselines from the pin at the newest target |

The test failures: `typescript_baselines` (the lines above);
`syntax_and_named_gaps_lack_support_and_other_errors_do_not` (`wording`);
`entries_preserve_explicit_undefined_in_defaulted_parameter_declarations`
and `entries_report_defaulted_parameter_reads_without_raw_storage_undefined`
(`runner-narrowed`: they pass in `typescript-narrowed`);
`entries_prefer_retained_loop_reads_and_keep_erased_source_nodes`
(`codegen-shape`: the runner's source coverage of a loop, 7 entries where
it expects 8).

## Fixed in INT-009 (D-774)

- A generic `main`'s entry type arguments had no runtime test, so the
  engine's codegen failed on a bound it builds a descriptor of (I-672,
  fixture `generic_main_bound.ts`).
- An ancestor's field guard read the field's type from the most-derived
  instance, and a prelude wrapper interface's test admitted no structural
  value (I-678, fixtures `classes/field_narrowing_guard_ancestor_view.ts`
  and `wrapper_interface_methods.ts`).

The three fixtures pass in the run above. Parity scripts `963` to `966`
hold each fix to JavaScript's result through upstream's back end.

## The curated comparison (D-773)

The 27 packages of upstream's `submilli.toml` at the pin. The engine's
rules, capabilities and authority map on our tree, compared with its own
front end's item by item: 125 lines, by cause I-664 (96), I-671 (13), I-665
(10), I-670 (4) and I-307 (2). INT-009 counted 83, 11 of them on the forms
PRF-012 built (`named-iterator-protocol` 5, `catch-binding-error` 3,
`typed-multi-catch` 2, both catch rows 1); those packages,
`browserbase-stagehand` and `google-docs`, now compile, and their
authority items differ by I-664 (53 lines). I-662 and I-666,
which INT-008's review found, have no line: no curated package reaches
them. `google-sheets` fails in the engine's codegen on our tree with the
match-array carrier defect fixed upstream at `e319ffe7` (I-307, SUB-2466;
parity scripts 961 and 962).

## The adoption list

What upstream would need to adopt for this compiler to be its front end.

Filed upstream (D-791, 2026-12-09): SUB-2691 (`wording`, `diagnostic-count`,
`ts-rejects`, `upstream-rejects`, and `help` in the server's JSON), SUB-2692
(I-671), SUB-2693 (the TypeScript conformance runner), SUB-2694 (I-070) and
SUB-2695 (the `js-*` fixtures).

### Contract rows

| Row | What | Upstream |
|---|---|---|
| CD-002 | Diagnostics content: TypeScript's message text for ported checks, hints as `help`, related locations as `notes` | Approved; upstream's tests and fixtures that match its own wording (class `wording`: 40 tests, 703 fixtures and 10 ECMA-262 cases) restated by TypeScript's text plus the hints in `help` and `notes` (no code in `Diagnostic`, CD-002; SUB-2691). Upstream's server JSON drops `help` (`docs/diagnostics.md`): it should carry it |
| CD-031 | The constraint of an `infer` name | Approved, in upstream at the pin (SUB-2508); INT-079 builds ours |
| CD-035 | The value of an overloaded package function | Implemented (INT-125), in upstream at the pin (SUB-2645) |
| CD-041 | A dependency's re-exported symbol under its own mangled name | Implemented (INT-136), in upstream at the pin (SUB-2673, SUB-2675) |
| CD-042 | Whether a static method or accessor reads `this` | Implemented (INT-138), in upstream at the pin (SUB-2682) |
| CD-043 | A class's own `abstract` flag | Implemented (INT-139), in upstream at the pin (SUB-2683) |
| CD-046 | A static a class lists as its own though inherited | Implemented (INT-138), in upstream at the pin (SUB-2684) |

The earlier `Approved` rows are `Implemented` at the pin.

### The engine's analyses

- I-662, I-664, I-665: done at `8f37a4b9` (SUB-2679; INT-446, D-1750): the
  analysis reads an alias's body, and an element and a held chain over a
  structural receiver as a property. Their lines left the curated comparison.
- I-670: the analysis's known functions hold the prelude's class
  constructors.
- I-666: a template's value named `toString`, not `String`.

### Upstream's sources, tests and fixtures

- I-671: the curated packages rewritten where TypeScript rejects them.
  Done for `import { delete }` and `in` of `unknown` (SUB-2692), and for an
  interface's value as an HTTP body at `d77f62a4` (SUB-2902, SUB-2903, SUB-2907;
  INT-545): all 27 compile.
- `ts-rejects`, `wording`, `diagnostic-count`: tests and fixtures
  restated in TypeScript's terms (D-173).
- `upstream-rejects`: a fixture that expects an error TypeScript does not
  give is restated in TypeScript's terms, unless its rule is a row of
  ours: the `planned:<row>` fixtures keep their expected error, which our
  PRF row builds, and `docs/profile-closure.md` §3 lists the rest for the operator.
- Done (SUB-2693): upstream's TypeScript conformance runner (§ "The
  TypeScript conformance"): baselines from the pin's TypeScript rather than `tsc`
  5.9.3; a same-span `Narrowed`'s `source` skipped as a parameter's input
  is; a chain paired by its parts; types compared as types, not text; and
  an error judged a syntax gap by its own source, not by upstream's parser
  giving the same text.
- D-752: tests that edit a declaration's `types` by hand also edit its
  `runtime_types`.
- A test whose script fails to compile should fail, not wait: INT-009's three
  `hang` tests waited forever on a script that did not compile (PRF-012
  removed the cause, not the wait).
- Tests that call `typecheck_to_typed_ast` and then edit or inspect the
  tree's shape (`hand-built`, `codegen-shape`) build their tree with the
  front end they test.
- Done (SUB-2695): the fixtures that assert upstream's own semantics where JavaScript's
  differs (`js-*` classes above): a declared field exists, a subclass's
  write makes its own static, a spread of a cast value copies the value,
  and a guard tests only the declared type.
- I-070: the prelude declares TypeScript's signatures (predicate
  overloads, `Array.from`, `flat`, `Object.assign`).
- I-307: fixed upstream (SUB-2466), at the pin since INT-150.

### The runtime's documents (D24)

The running code wins (§15 of `docs/divergences.md`). Fixes to file
against `~/git/submilli/spec.md` (at `c55651ac`) and upstream's
conformance notes:

- Bitwise operators: "No bitwise operators in Phase 1" (line 1318), the
  deferred rows (3325, 3402). The runtime supports them.
- Computed property names: "Never" (3318, 3497). String-key computed
  literals work.
- `import *`: "No wildcard imports" (2866) and "Never" (3461), against
  §1.10's "accepted as a synonym" (2258).
- Arrow functions: "Return type required" (3372). Arrows infer it.
- Destructuring defaults and nested destructuring: "Never" (3468, 3469).
  They run.
- Lone surrogates: `crates/conformance/skips/JSON.md` calls them
  "unrepresentable". Spec §1.7 and the fixtures support them.
- `JSON.stringify`'s space argument: `crates/conformance/rejected/JSON/
  stringify/space-number.js` and `skips/JSON.md` say it takes none. The
  spec and the declaration allow it.
- `ReferenceError`: the inventory's RT-262 note says it does not exist.
  The spec lists it (lines 897, 1026).

## The entries INT-009 owned

- I-034 (`runtime_types` registration): no suite reaches it. Closed.
- I-205 (`needs_box`): no suite failure is a boxed union's. Closed as
  harmless.
- I-654 (`imported_packages`): no embedder fails to link. Closed.
- I-070, I-666: on the adoption list above. I-662, I-664, I-665: closed (INT-446).
- I-125 (`@call`): done by INT-029 (D-240).

The entries INT-009 found: I-670 to I-683 (I-672 and I-678 fixed here;
I-673 to I-676, I-679, I-680 and I-683 owned by INT-142, which fixed them
or, I-679's weak type and I-683, attributed them (D-784 to D-788); I-677 by
PRF-009, which fixed it (row `host-generics`); I-682 by PRF-010, which closed it; I-681 the pin's own, row
`binding-hole-implicit-any`).
