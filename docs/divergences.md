# Submilli divergences: what we remove, reject, flag and change

This is the managed list of every way this compiler differs from TypeScript at
the pin (`microsoft/TypeScript@3e9236361fa9`, TypeScript 7.1.0-beta). It covers
code removed from the repository and every language difference in `submilli`
mode. `pin` mode has no language differences; see `AGENTS.md` "Two modes".

The target is TypeScript (D-173). A difference from it holds only with an
operator decision (the operator review below, the O-rows), or as a planned
refusal (`not-lowered`) of a construct the lowering does not reach yet.
Upstream's back end is no reason to refuse a program (D-190): where it
rejects a correct tree or runs it unlike JavaScript, that is a `runtime`
row with its upstream issue, and the compiler goes on as if it were fixed.
The sources below are evidence, not authorities over the language:

1. The runtime: `~/git/submilli/spec.md` (language spec, read 2026-11-07) and
   the behavior of `~/git/submilli-public` at `88625380` (`RT`; the contract
   pin since INT-012, D-126, D-130; `ecfff0c7` from D-081, `e983a4f3`
   before; rows citing `ecfff0c7` or `57029ce4` were true there, and the pin
   moved nothing they say). Compiled programs run there.
   It is what the back end runs, so it is the evidence for a runtime gap or
   a `runtime` row.
2. Operator decisions recorded in `docs/decisions.md`: the only source of a
   language difference.
3. submilli-tsc2's profile (`T2`: `~/git/submilli-tsc2/docs/typescript-differences.md`,
   `language-profile.md`): history only.

The research that merged these sources, with section references for every row,
is `docs/research/2026-10-28-divergence-inventory.md`.

## How to maintain this list

- Every row has an ID, an owner issue in `docs/plan.md` and a status:
  `Planned`, `Done` (implemented, tested, owner issue Done), `Dropped` (with
  the decision that dropped it) or `Proposed` (a new difference from
  TypeScript the agent found, such as an unsoundness, awaiting the
  operator's decision; nothing depends on it, and the compiler keeps
  TypeScript's behavior until it is approved, D-173).
- A change that implements, adds, alters or drops a row updates the row in the
  same commit and names the test that proves it. An implemented divergence
  missing from this list is a major review finding.
- New rows take the next free ID in their section. IDs are never reused.
- Diagnostic codes: pin checks keep their `TS` code and text; Submilli rules
  use `STC` codes (D-013). A code shown as `STC—` is assigned when its owner
  issue lands, in `docs/diagnostics.md`.

Classes:

| Class | Meaning |
|---|---|
| `remove` | Code deleted from the repository. |
| `reject` | Permanent compile error in `submilli` mode. `design`: the language never has it. `runtime-gap`: the runtime cannot execute it today; it becomes a flag when the runtime supports it. |
| `flag` | A Cargo feature of the compiler, off by default (O-48). Off: a dedicated diagnostic. On: exact pin checking. |
| `strict` | An extra rule that only adds diagnostics, at one named hook (`hook_<id>`). |
| `model` | The checker types something differently from TypeScript because the runtime executes it differently. Each row has a decision. |
| `relax` | Accepted although TypeScript rejects it. Each row has a decision. |
| `runtime` | The runtime behaves differently and no compile-time change follows. Listed so help text and the LLM docs can state it. |
| `rule` | A Submilli-only check after type checking (main, capabilities, docs, ...). |
| `keep` | TypeScript behavior we keep on purpose although an earlier source removed it. |

## 1. Code removed from the repository

Line counts are from the 2026-10-28 survey (`docs/research/2026-10-28-ts-rust-survey.md`).

| ID | What | Paths (lines) | Owner | Status |
|---|---|---|---|---|
| R-01 | Upstream project process: Theo's accountability rules, typechecker state, batch records, protected baselines, Blacksmith/zbook/dbook tooling, npm publishing, benchmarks, PGO/BOLT/memfast | `docs/typechecker-*` (87 MB), `docs/goport-*`, `scripts/goport` (27.5k), `scripts/{state*,upstream,audit,bench-apps,...}`, `npm/`, `UPSTREAM.*`, `.github/workflows/{release,bench-apps,testbox}.yml` | FND-001 | Done |
| R-02 | Language service, LSP, project service, formatter, token navigation, their file watchers | `ls` 66.9k, `lsp` 59.1k (with `goport_lsproto`), `project` 23.8k, `format` 8.1k, `astnav` 1.1k, `cmd` 1.4k, `ast/source_file_ls.rs`, the language service functions of `checker/services.rs`; `program/ls_program.rs` and `ast/file_version.rs` stay for the compile path and watch mode (D-033: DEL-006, ARC-002, ARC-003) | DEL-001 | Done |
| R-03 | Native API server, IPC, JSON-RPC, external content mappers | `api` 25.5k, `ipc` 5.6k, `jsonrpc`, `contentmapper` 7.8k, `spanmap.rs`, the content mapper paths of the loader, tsconfig, checker, emit and `execute` (D-034); exclusions `contentmapper` | DEL-001 | Done |
| R-04 | WebAssembly build of the compiler (D-012) | `crates/ts_wasm`, `[profile.wasm]`, `scripts/wasm`, the `wasm32`/WASI-gated code and the wasm-only build script of the retained crates | DEL-001 | Done |
| R-05 | Effect-TS diagnostics | `effect` 66.2k, `diagnostics/effect_catalog.rs`, `data/effect`, `tests/effect_*`, `scripts/effect` (FND-001, D-026); 3 checker hooks, `CompilerOptions.effect` with its plugin parsing and config merge, the program, tsc and build info patches (D-035) | DEL-002 | Done |
| R-06 | JavaScript emit: emitter, transformers, declaration emit, source maps, transpile, emit resolver | `transformers` 27.7k, `declarations` 6.5k, `emitter` 3.2k, `sourcemap` 2.4k, `transpile.rs`, `checker/emit_resolver*` 2.6k (its Go `emitsupport.go` part stays as `checker/symbols/declaration_visibility.rs`), the printer's source map writer and emit traits, `binder/reference_resolver.rs`, emit pool, dts twin, emit host and declaration diagnostics in `program.rs`, the incremental file emit (`execute/incremental/emit_files.rs`), `bin/goport_emit.rs`; the pseudochecker and `frontend/outputpaths.rs` stay (D-036); exclusions `output`, `sourcemap`, `sourcemaprecord`, `declaration-emit` and `emit-order` | DEL-003 | Done |
| R-07 | Command line, build mode, incremental, watch, tracing, pprof, `--init`, `--showConfig`, help; one thin CLI stays (`submilli-tsc check`, D-040) | `execute` 23.3k (the Go `diagnosticwriter` part of `execute/tsc/diagnostics.rs` moved to `frontend/diagnosticwriter.rs`), `bin` 3.4k, `fswatch` 8.7k (its OS error text moved to `frontend/syscall.rs`), `tracing.rs` and the checker's and loader's trace hooks, `pprof.rs`, `tsoptions/show_config.rs`, the `--fast` flag of `fast_mode.rs`, the tsc-only loaders `program::{load, try_load, try_load_with, try_load_timed}`, `examples/buildinfo_roundtrip.rs`; the harness reads `@incremental` configurations through the plain program (D-038); project references moved to R-21 (D-039) | DEL-004 | Done |
| R-21 | Project references in the program: the reference file mapper and parse tasks, source and output redirects, redirected-reference module resolution, reference verification, the checker's and module specifiers' reference lookups (tsconfig `references` parsing is R-14's); package redirects stay (D-041) | `frontend/compiler/project_references.rs` 1.0k, about 600 mentions in `frontend/compiler`, `program.rs`, `program/publish.rs`, `checker`, `modulespecifiers`, `frontend/module`, the program-side data of `tsoptions/parsed_command_line.rs` (D-041) | DEL-012 | Done |
| R-08 | Port-only performance machinery: `--fast`, lazy members, `flow_skip`, hand-proved memos (identmatch1, distribution memo, `member_mask`, `UnionCalls`), THP guard, jemalloc, 53 `GOPORT_*` switches, lib parse/bind snapshots (D-018) | `fast_mode.rs`, `checker/lazy_members.rs`, `checker/flow_skip.rs`, `thp_guard.rs`, `jemalloc_layout.rs`, `*/lib_*snapshot.rs`, `*.bin`, `frontend/compiler/resolve_ahead.rs`, the `goport` profile (D-042) | DEL-005 | Done |
| R-09 | Checker pool, worker threads, parallel bind, Go goroutine/WaitGroup/errgroup/context emulation (D-005); one checker per program on the caller's thread (D-043) | the checker pools of `program.rs` and `program/ls_program.rs` with the checker association split and the symbol id carry (`ast/utilities/kinds.rs`), parallel and early bind, the parse workers of `frontend/compiler/files_parser.rs` with their stat caches and the shared resolution cache of `frontend/module/cache.rs`, the helper and free threads, `WorkerSeed` and the synthetic and symlink cache seeds, `panic_value.rs` (`GoThread`, wait and work group tasks), `gostd/{errgroup,context,timer,stack,runtime}.rs`, `frontend/core_workgroup.rs`, the goroutine and timer part of `gostd/local.rs`, Go `context` in the checker and diagnostics API, `ProgramOptions.single_threaded` | DEL-006 | Done |
| R-10 | Localization and unused Go stdlib emulation: English messages only; the `locale` option (moved from R-14, D-045) | `locale.rs` 7.1k, `diagnostics_loc.rs`, `data/loc`, `gostd/{collate,norm,url,netip}`, `gostd/data`, the `locale` option and its validation, the norm step of `scripts/gen-unicode` (D-045) | DEL-007 | Done |
| R-11 | JSX: scanner, parser, checker, options; `.tsx` input (never enters a program; module resolution keeps its `.tsx` probes and reports a `.tsx` result with TS6142), the JSX syntax kinds and nodes, the per-file language variant (JS and JSON files parse in the standard variant), the JSX pragmas and the JSX runtime import, the options `jsx`, `jsxFactory`, `jsxFragmentFactory`, `jsxImportSource` and `reactNamespace` (moved from R-14, D-046) | `checker/jsx_*` 2.6k, the JSX branches of 30 checker files, the parser's and scanner's JSX paths, the JSX nodes of `tools/ts_ast_codegen/spec/ast.json` and `ast/`, the printer's JSX emit, the program's JSX runtime import; exclusions `jsx` | DEL-008 | Done |
| R-12 | Decorator checking and its options (the parser keeps parsing decorators so the gate can reject them) (D-047) | the checker's decorator functions and arms, `get_additional_js_syntactic_diagnostics`, `experimentalDecorators`, `emitDecoratorMetadata` | DEL-009 | Done |
| R-13 | JavaScript inputs: `.js`/`.jsx`/`.mjs`/`.cjs` never enter a program, the options `allowJs`, `checkJs`, `maxNodeModuleJsDepth` and `noEmitForJsFiles` (the last two moved from R-14, D-048), the JSDoc reparser with its node kinds and the AST fields only it wrote (`FullSignature`, four `Type` fields, the modifiers of `BinaryExpression`), CommonJS binding, the JS forms of expando binding, JS syntactic and JSDoc diagnostics, the plain JS diagnostic filter, every `is_in_js_file` branch. TypeScript's own expando assignments (`F.x = v` on a function or const function) and JSON files stay, and JSDoc comment parsing stays for TypeScript tags (`@deprecated`, `@param`, `@capability`) | `parser/reparser.rs`, JS paths in parser, binder, checker and loader (D-048) | DEL-010 | Done |
| R-14 | tsconfig machinery and options of removed features: tsconfig/jsconfig files, `extends`, `references`, plugins, every emit, JS and build option, with their program checks; `importHelpers`, `noEmitHelpers` and `rewriteRelativeImportExtensions` with the emit helper checks, the deprecated options that only had removal messages (the JSX options moved to R-11, D-046; the decorator options to R-12, D-047; the JS options to R-13, D-048; D-049) | `frontend/tsoptions`, `options_json.rs`, `frontend/outputpaths.rs`, `program/emit_result.rs`; exclusions `tsconfig` and `option:<name>` | DEL-011 | Done |
| R-15 | Node module resolution: `node_modules`, `package.json` exports/imports, `typesVersions`, symlinks, `@types` inclusion. Kept for `pin` mode only (D-134): reduced to relative names, 318 corpus configurations (723 passes, 211 cases) lose a pass, past the threshold of 119 (1% of the 11,908 passing configurations); every program of the product resolves through Submilli's resolver (`crates/submilli-tsc/src/modules.rs`), so no product path reaches it. Tests: `crates/submilli-tsc/tests/submilli_tsc.rs` (`check_resolves_imports_by_module_path_and_package_name`), `boundary::tests` (the pin's resolver on disk) | `frontend/module` 7.9k, `packagejson.rs`, `semver.rs` (kept) | INT-003 | Done |
| R-16 | Process globals and leaks: the `FILE_BLOCKS` node registry, `prog()` and `&'static GoProgram` with the `CompilerOptions` it holds, program versions that share file versions (D-050), thread-local synthetic arenas, `Box::leak` | `ast/store.rs` 10k, `core.rs`, `ast/synthetic.rs` | ARC-009, ARC-010, ARC-002, ARC-003, ARC-004, ARC-011, ARC-005 | Done |
| R-17 | Go panic emulation: `panic_value.rs`, `go_assert!`, `go_panic*`, `go_nil_dereference*`, Go `recover` through `catch_unwind`, `unported!`, exit codes 2 and 70 | 216 + 118 + 341 sites, 87 `catch_unwind` | SAF-001 to SAF-013 | Planned |
| R-18 | Go standard-library emulation: `gostd::{slices,errors,strconv,debug,local,runtime,backtrace}`, `GoError`, `GoUnit`, `GoMap` | `gostd` 24.2k (793 outside uses), `GoError` 1,309 uses; what stays has no std equivalent (D-065) | ARC-008 | Done |
| R-20 | JavaScript target and TypeScript's library (D-025, operator O-113): the `target`, `lib`, `noLib`, `module` and `moduleResolution` options; target-dependent checker branches, fixed at the newest language level; the 116 embedded `lib.*.d.ts` and lib selection, moved to the dev harness as `pin`-mode test data | `options.rs`, the target, module and resolution branches, lib selection in the loader (DEL-011, D-049, exclusions `option:<name>`); `frontend/bundled/embed.rs` and `noembed.rs`, the `noembed` feature, `libs/` (4 MB), `copy-libs.sh` and `Fs::static_text` (INT-011, D-103, D-128: the harness reads the files from the pinned checkout, `frontend::bundled` under `test-support`, and the command line checks with the runtime's declarations, D-129); `core/lib_names.rs` went with the interner (ARC-011, D-058) | DEL-011, INT-011 | Done |
| R-19 | Checker branches for options `submilli` mode never sets (`strictNullChecks: false`, ...), decided per option (D-019) | checker, relater | CLN-002 | Planned |

## 2. Rejected constructs

Permanent errors in `submilli` mode, checked by the syntax gate (PRF-001) or
the owner issue named. Kind: `design` or `runtime-gap` (see Classes), or
`compiler-gap` for the temporary rows `not-lowered` (what this compiler
cannot lower to the runtime's `TypedAst` yet, D-095), and `module-names`
and `module-specifiers` (D-097, D-101), which INT-003 retired. Codes
STC0004 to STC0024 continue submilli-tsc2's catalog.

| ID | Construct | Kind | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| jsx | JSX, `.tsx` input | design | STC0004 "JSX and TSX input are excluded"; use `.ts` and calls | PRF-001 | Planned |
| js-input | `.js`/`.jsx`/`.mjs`/`.cjs`, `allowJs`, `checkJs` | design | never enters the program; harness label `excluded:js` | DEL-010 | Done |
| jsdoc-types | JSDoc-only type syntax `*`, `?T`, `T?`, `!T` | design | STC0021; write `T \| null`, `name?: T` | PRF-001 | Planned |
| decorators | decorators, metadata reflection | design | STC0005; express it with ordinary functions | PRF-001 | Planned |
| var | `var`, hoisting | design | STC0007; use `let` or `const` | PRF-001 | Planned |
| delete | `delete` of anything but an optional property (unsound: element deletes make holes); `delete o.p` on an optional property is allowed and needs a TypedAst node plus runtime support for removing a field (operator, O-77; CD-009) | design | STC0008; RT help: keep keys in a `Map` and call `map.delete(k)` | PRF-001 | Planned |
| import-equals | `import x = require(...)`, `import x = N.y` | design | STC0009; use an ESM import | PRF-001 | Planned |
| export-equals | `export =` | design | STC0010; use named exports | PRF-001 | Planned |
| require | `require(...)`, `module.exports`, `exports` (lexical, even when shadowed) | design | STC0011; use a static import | PRF-001 | Planned |
| with | `with` | design | STC0012; qualify the accesses | PRF-001 | Planned |
| hashbang | a hashbang line `#!...` at the start of a source (TypeScript skips it as trivia; the runtime's lexer has no such rule and reports "unexpected character `#`", `crates/interpreter/src/lexer.rs:247` at `ecfff0c7`; the spec is silent) | runtime-gap | STC—; RT "unexpected character `#`"; delete the line. Until PRF-001 the API accepts it (D-087, D-099) | PRF-001 | Dropped (D-174, PRF-011: the evidence is upstream's lexer, its front end; TypeScript skips the line) |
| lexer-whitespace | characters TypeScript reads as whitespace or line terminators that the runtime's lexer rejects: U+FEFF after the first character, U+200B, U+0085, U+2028, U+2029 (upstream's `parse_script` reports "unexpected character `\u{…}`" for each, `crates/interpreter/src/lexer.rs:261` at `ecfff0c7`; the spec is silent) | runtime-gap | STC—; RT "unexpected character"; replace the character with a space or a line break. Until PRF-001 the API accepts them (D-087, D-099) | PRF-001 | Dropped (D-174, PRF-011: the evidence is upstream's lexer, its front end; TypeScript's reading) |
| string-escapes | an escape in a string literal outside the runtime's set (`\"`, `\'`, `\\`, `\/`, `\n`, `\t`, `\r`, `\b`, `\f`, `\v`, `\0`, `\uXXXX`, `\u{…}`): `\x41`, `\q`, a line continuation; TypeScript reads `\q` as `q`, the spec makes it an error ("Strings": "Any other escape is an error rather than JavaScript's silent identity escape"; the runtime's lexer reports "unknown escape sequence", `crates/interpreter/src/lexer.rs:851` at `88625380`) | strict | RT "unknown escape sequence `\q`"; write the character, or `\uXXXX`. Until PRF-001 the API accepts and lowers it, as TypeScript reads it (found by the INT-004 review, D-160) | PRF-001 | Dropped (D-174, PRF-011: the spec and upstream's lexer only; TypeScript reads `\q` as `q`) |
| runtime-evaluation | `eval`, `Function`, `new Function`, also through `.call`/`.apply`/`.bind`; `eval`/`arguments` as binding names | design | STC0013 | PRF-001 | Planned |
| dynamic-import | `import()` | design | STC0014; use a static import | PRF-001 | Planned |
| function-expando | `f.p = v` on a function value; an interface with a call signature plus fields | design | STC—; a separate binding, or an object with a method | PRF-001 | Planned |
| prototype-mutation | `f.prototype`, `__proto__`, `Object.create`, descriptors, `Object.defineProperty` | design | STC—; RT has no prototypes | PRF-009 | Planned |
| array-holes | array literal holes `[1, , 3]` (destructuring holes `[, x]` stay legal) | design | STC—; RT "expected expression"; write `undefined` explicitly or build the array | PRF-001 | Planned |
| using | `using`, `await using` | runtime-gap | Cargo feature `using`, off; needs `symbols` (and `async` for `await using`) (operator, O-88); help when off: `try`/`finally` | PRF-001 | Planned |
| template-index | template-pattern index signatures `[k: \`a${string}\`]` and template-pattern `Record` keys | keep | allowed as TypeScript: the runtime accepts and executes them since `aa95aef0` (D-082, revises O-89); no `TypedAst` extension (upstream's `IndexSignature` carries the key domain) | INT-006 | Dropped |
| number-index | `number` index signatures, `string \| number` signatures, `Record<number, V>`, numeric-enum and numeric-literal keys | keep | allowed as TypeScript: the runtime accepts them since `aa95aef0`, converting a number key to its JavaScript property name (D-082, revises O-46). Generic `Record<K, V>` keys that do not resolve stay rejected: row record-key-normalization | INT-006 | Dropped |
| labels | labeled statements, `break`/`continue` with a label | runtime-gap | Cargo feature `labels`, off, with its `TypedAst` extension (operator, O-56; CD-008); help when off: extract a function and `return` | PRF-001 | Planned |
| for-in | `for (k in o)` | keep | allowed, lowered to a `for-of` over `Object.keys(o)` in the runtime's key order, with nothing iterated for a nullish `o`, as upstream's parser lowers it since `00868ded` (operator, O-57; D-130). `for…in` over a primitive keeps tsc's TS2407, which upstream accepts like `Object.keys`, and a destructuring head keeps TS2491 | INT-006 | Dropped |
| comma | comma operator | keep | allowed, lowered to `Sequence`/`EffectThen`; a `TypedAst` extension only if needed (operator, O-53; CD-007) | INT-006 | Dropped |
| prefix-update | prefix `++x`, `--x` | keep | allowed, lowered to an assignment (operator, O-52) | INT-006 | Dropped |
| tagged-templates | tagged templates, `String.raw` | runtime-gap | Cargo feature `tagged-templates`, off, with its `TypedAst` extension gated by the same feature (operator, O-55; CD-008) | PRF-001 | Planned |
| call-spread | spread arguments `f(...xs)` | keep | allowed as TypeScript (operator, O-54); the runtime executes them since `6deaa4a9` (SUB-2138), and lowering sets upstream's `call_spread_values`, `tuple_call_spread_sources` and `call_spread_index_reads` (no extension; CD-007 keeps the comma only). An array literal spread into fixed parameters (`f(...[5, 6])`), which tsc accepts and upstream's checker rejects, is lowered as a tuple spread (D-127); optional tuple elements: row call-spread-optional-tuple | INT-006 | Dropped |
| call-spread-optional-tuple | a spread of a tuple with optional elements into fixed parameters (`f(...t, "x")` with `t: [number, string?]`): the positions depend on the run-time length | runtime-gap | RT's rejection; pass the elements explicitly. Lifted by upstream SUB-2144 (D-127). Dropped by D-190: the back end is no reason to refuse. The construct is lowered as TypeScript means it when INT-006 reaches it (`not-lowered` until then), and if the back end rejects the tree or runs it unlike JavaScript, that is a `runtime` row (§12) with its upstream issue and a ledger entry | INT-006 | Dropped (D-190) |
| spread-host-backed | `{ ...v }` where `v`'s type is a host-backed standard-library interface (`Response`): the spread copies shape fields and a host view has none | runtime-gap | RT "cannot spread host-backed interface `X` into an object literal"; copy the needed properties explicitly (D-127). Dropped by D-190: the back end is no reason to refuse. The construct is lowered as TypeScript means it when INT-006 reaches it (`not-lowered` until then), and if the back end rejects the tree or runs it unlike JavaScript, that is a `runtime` row (§12) with its upstream issue and a ledger entry | INT-006 | Dropped (D-190) |
| spread-built-in | `{ ...v }` where `v`'s type is an interface backed by a non-structural built-in (`Map`, `Set`, `RegExp`) or an array: TypeScript types members the run time does not copy | strict | RT "cannot spread interface `X` whose runtime backing is not a structural object"; copy the needed properties explicitly (D-127). A soundness rule with no operator decision: `Proposed` (rule 4, D-174); `const m = new Map([["a", 1]]); const o = { ...m }; o.size` is `number` to TypeScript and `undefined` at run time. TypeScript's behavior until the operator decides. Approved by the operator 2026-11-11 (O-118, D-176): the proposal; until it is built, TypeScript's behavior | PRF-009 | Planned |
| mapped-built-in | `Partial`, `Required`, `Readonly`, `Pick` and `Omit` (and user-written mapped types) over a host- or built-in-backed interface: an object-typed slot cannot hold a host value | runtime-gap | RT (SUB-2142's invalid cases); name the needed fields in an object type (D-127). Dropped by D-190: the back end is no reason to refuse. The construct is lowered as TypeScript means it when INT-005 reaches it (`not-lowered` until then), and if the back end rejects the tree or runs it unlike JavaScript, that is a `runtime` row (§12) with its upstream issue and a ledger entry | INT-005 | Dropped (D-190) |
| arguments | the `arguments` object (unsound: `any` elements) | design | STC—; use a rest parameter (operator, O-59) | PRF-001 | Planned |
| this-outside-class | `this` outside class bodies and `this:` parameters (unsound when a method is detached); polymorphic `this` types inside classes are allowed and lowered (operator, O-60, O-71) | design | RT "`this` is only valid inside a class method or constructor body" | PRF-008 | Planned |
| computed-methods | computed method names in object literals | keep | allowed, lowered to a computed key holding a function value (operator, O-61) | INT-006 | Dropped |
| generic-function-expressions | generic function expressions, generic nested functions, generic call signatures | runtime-gap | Cargo feature `generic-closures`, off, with its `TypedAst` extension (operator, O-63; CD-008) | PRF-001 | Planned |
| construct-signatures | `new (...)` signatures in object types; classes as values (`typeof C`, passing a class) | runtime-gap | Cargo feature `class-values`, off, with its `TypedAst` extension (operator, O-64; CD-008); help when off: pass a factory function | PRF-001 | Planned |
| tuple-rest | rest elements in tuple types; the empty tuple `[]` is allowed if the existing `Tuple` represents it | runtime-gap | Cargo feature `tuple-rest`, off, with its `TypedAst` extension (operator, O-65; CD-008). It also covers `Parameters<F>` of a function with a rest parameter, which needs a rest tuple (upstream: "would need a tuple with a rest element", D-127) | PRF-001 | Planned |
| object-literal-accessors | `get`/`set` accessors in object literals (class accessors stay) | runtime-gap | Cargo feature `object-accessors`, off, with its `TypedAst` extension (operator, O-62; CD-008); help when off: use a class or a plain field | PRF-001 | Planned |
| ambient-declarations | `declare` in user source. Two modes (operator, O-86): script compiles, which the server uses, reject every `declare`; package compiles, which `submilli build` uses, accept `declare` as TypeScript does, and the Submilli runtime adds its own rule on top of this compiler that `declare` appears only in `src/config.ts`. Config values are substituted as upstream's `compile_package_configured` does (row `package-config`, INT-009). The mode follows the entry point (a script: an `infer*` script, `compile`'s, a package test; a package: `infer_package*`; the command line's files are modules, D-149); a separate per-compile switch would be a contract row | design | script mode: STC0032 "`declare` is not allowed in a script" at each `declare`, after the check. Tests: `crates/submilli-tsc/tests/bindings.rs` (`a_declare_in_a_script_is_an_error`) | INT-013 | Done |
| nested-destructuring | nested destructuring; object destructuring in a `for-of` head; optional destructured parameters | keep | allowed, lowered recursively (operator, O-58) | INT-006 | Dropped |
| enum-forms | mixed number/string enum members, reverse mapping (`const enum` and constant computed members are allowed and lowered, O-66) | runtime-gap | Cargo feature `enum-forms`, off, with its `TypedAst` extension (operator, O-66; CD-008) | PRF-001 | Planned |
| class-forms | class expressions and classes below module top level (Cargo feature `nested-classes`, off, O-68; CD-008). Allowed and lowered: `abstract` and `protected` (O-69; exported `protected` members need CD-006), static accessors, static blocks and `#private` (O-70) | runtime-gap | RT "a `class` must be declared at the top level of the module" | PRF-008 | Planned |
| interface-merging | class + interface declaration merging (unsound) is rejected; interface `extends` is allowed with a `TypedAst` extension (O-72, CD-005) and repeated interfaces merge (O-73) | design | STC—; "a class cannot merge with an interface" | PRF-008 | Planned |
| satisfies | `satisfies` | keep | allowed, checked as TypeScript and dropped in lowering (operator, O-67) | INT-006 | Dropped |
| default-exports | `export default`, a default import combined with named imports; `import x from "pkg"` keeps the runtime's meaning (the package namespace) (operator, O-74) | runtime-gap | RT "`export default` is not supported" | PRF-008 | Planned |
| export-star | `export *` | keep | allowed, expanded into named re-exports at compile time (operator, O-75) | INT-006 | Dropped |
| side-effect-imports | `import "./x"` | keep | allowed as TypeScript (operator, O-91): module top-level code runs in import order; a `TypedAst` extension if the existing form cannot express it (CD-011) | INT-006 | Planned |
| import-cycles | circular imports between a package's modules: the first cycle upstream's `topo_order` finds (modules in name order, depth first; edges are the relative specifiers of top-level import and export declarations, a side-effect import and `export *` included), none looked for when a relative import names no module (D-137) | design | STC0029 "circular import: a -> b -> a" with upstream's help, at the specifier that closes the cycle; the pin's diagnostics stay. Tests: `crates/submilli-tsc/tests/modules.rs` (`a_circular_import_is_an_error_naming_the_cycle`, `only_the_first_cycle_is_reported_and_none_beside_a_missing_module`, `a_long_cycle_is_found_without_recursion`) | INT-003 | Done |
| regex-features | lookahead, lookbehind, backreferences, Annex B escapes, the `d` and `v` flags: whatever the runtime's regex engine rejects. Cargo feature `regex-features`, off (D-086, O-115); when on, the pattern checks as TypeScript does and lowers unchanged (a pattern is a string in the `TypedAst`, so no extension), and the runtime's engine decides until it supports them (SUB-2078). An invalid pattern is a compile error either way | runtime-gap | RT "lookbehind ... is not supported" | PRF-009 | Planned |
| absent-globals | `Date` (use `Temporal`), `Proxy`, `Reflect`, `WeakMap`, `WeakSet`, `WeakRef`, `Intl`, `ArrayBuffer` and typed arrays other than `Uint8Array`, `globalThis`, `Function`, `setTimeout`, Node and browser APIs | design | a global nothing declares is the pin's TS2304 (or its library suggestion, I-028); one the pin's checker needs (`Function`, `CallableFunction`, `NewableFunction`, `IArguments`, `Symbol`, `SymbolConstructor`, `globalThis`, `FlatArray`, `TemplateStringsArray`, `ImportMeta`, and every name the renderer makes, prefix `__submilli_`, but a caller's own member) is STC0027 "`<name>` is not available in Submilli" (D-106, D-108); TypeScript's utility types are not absent (§3, D-111). The help naming the replacement (RT: `Date` → `Temporal`) is DIA-002's. Tests: `crates/submilli-tsc/tests/global_scope.rs` (`globals_the_runtime_lacks_are_not_found`, `names_only_the_checker_needs_cannot_be_named`, `checker_only_names_are_caught_however_they_are_reached`, `the_renderers_own_names_are_not_a_callers`); the command line reports it in every file of its program (INT-011, D-129; `crates/submilli-tsc/tests/submilli_tsc.rs`, `check_reports_names_only_the_checker_may_use`) | INT-002, INT-011 | Done |
| not-lowered | every construct the lowering cannot express yet, until INT-004 to INT-007 lower them: since INT-004 (D-154, D-157), in a script, every statement, expression, operator and type outside the lowering's subset, every read the pin's checker narrowed (its recorded type is not the binding's declared type, or, for a value or property of the global scope, not the declaration's); since INT-014 (D-177) the subset holds a script's imports of packages, the values, functions, methods and properties of the global scope, the intrinsics, a script's generic functions and a member through a type parameter's bound, and refuses what D-177 lists beside them (a function or method read as a value, a generic or type-guard function or method of a package, an optional method, a default that is no literal, a rest parameter of named element types, `JSON.stringify` with a replacer, a call of a value of a type parameter whose bound is a function type (one whose bound is an interface with a call signature is called through it), a comparison or a condition on a value of the types it adds, `?.` but a property read through a bound, a member through a bound that is itself a type parameter (`U extends T`: the view's type is INT-005's; "the type `T`", at the value), an interface whose declaration does not decide its runtime test, a value or a result whose declared type is no lowering of the type the checker reads from the rendered declaration (a type alias, a refinement, a read-only view of a primitive, `-0`), a package test's import of a relative module); every statement of a package until INT-007 (D-087, D-095). Not a language rule, and none of it is refused because of the back end (D-190): a temporary rejection of programs the lowering does not reach yet, so that the API never returns a partial `TypedAst` | compiler-gap | STC0025 "this compiler cannot lower a `<SyntaxKind>` to the runtime's typed AST yet" ("an" before a vowel), or "… the type `<T>` …", "… the operator `<op>` …", "… the narrowing of `<x>` …", "… the reference to `<x>` …", "… a documentation comment …", and the phrases of `docs/diagnostics.md` STC0025, one per construct, at the outermost one, only when the check reports no error; help: the program type checks but cannot be compiled until the lowering supports the construct. Tests: `crates/submilli-tsc/tests/lowering.rs`, `crates/submilli-tsc/tests/lowering_global_scope.rs`, `crates/submilli-tsc/tests/api.rs` (`a_construct_the_lowering_cannot_express_is_an_error_naming_it`, `a_valid_package_reports_what_the_lowering_cannot_express_in_each_module`) | INT-006 | Planned |
| static-property-receiver | a property of an interface of static dispatch (`NumberConstructor`'s `MAX_SAFE_INTEGER`) read from a computed value: `nums().MAX_SAFE_INTEGER`, `show(n)?.NaN`. INT-014 refused it (D-183) because upstream's codegen does not evaluate the receiver | runtime-gap | none: the refusal is removed (D-190, D-191). The read lowers as TypeScript means it, `InterfacePropertyAccess` with its receiver; the back end's failure is the `runtime` row of the same name (§12, SUB-2245). Test: `crates/submilli-tsc/tests/lowering_global_scope.rs` (`a_property_read_from_a_computed_value_keeps_the_value`) | INT-014 | Dropped (D-190) |
| json-stringify-no-text | `JSON.stringify(v)` where JavaScript always gives `undefined`: `v`'s type is a function type, a constructor, or a type parameter bounded by one. INT-014 refused it (D-183) because the back end stops the program | runtime-gap | none: the refusal is removed (D-190, D-191). The call lowers with any value, typed `string` as TypeScript types it; the back end's failure is the `runtime` row `json-stringify-undefined` (§12, SUB-2190), and the typing is row `json-stringify-result` (`Proposed`). Test: `crates/submilli-tsc/tests/lowering_global_scope.rs` (`json_stringify_takes_a_value_that_has_no_json_text`) | INT-014 | Dropped (D-190) |
| generic-main | a script's `main` with type parameters (`function main<T>(): number`). INT-014 refused it (D-185) because the module upstream's codegen emits does not load | runtime-gap | none: the refusal is removed (D-190, D-191). A generic `main` is lowered as any generic function; the back end's failure is the `runtime` row of the same name (§12, SUB-2248). Test: `crates/submilli-tsc/tests/lowering_global_scope.rs` (`a_generic_main_is_a_function_as_any_other`) | INT-014 | Dropped (D-190) |
| static-interface-value | a value of another type in a place whose type is, or holds, an interface of static dispatch (`const B: BooleanConstructor = never`), and, by the same check, a value of one interface in a place of another whose members it has (`lowering/flows.rs`). INT-014 refused both (D-187, D-189) because the back end keeps no value of a static interface's type and has one carrier per interface | runtime-gap | none: the check is removed (D-190, D-191). TypeScript's types are structural, and a value moves as any value does. The back end's failure for a static interface is the `runtime` row of the same name (§12, SUB-2252); for the other interfaces the back end compiles the trees and runs a function or an object of the shape in such a place, and fails a static or host value there: the `runtime` row `interface-carriers` (§12, SUB-2114; parity `tests/callers.rs`). Tests: `crates/submilli-tsc/tests/lowering_global_scope.rs` (`a_value_moves_to_a_place_of_a_static_interfaces_type`, `a_value_moves_to_a_place_of_an_interface_it_has_the_members_of`) | INT-014 | Dropped (D-190) |
| module-names | package module names this compiler could not map to program files (D-097): not package-relative, read as a declaration file, differing only in case, deeper than 32 segments. Retired by INT-003 (D-135): every name has a program path (`/<name>.ts`, or `/__submilli_modules/<n>.ts` for one the program cannot read as written) and is checked | compiler-gap | none since INT-003 (STC0026 retired). Tests: `crates/submilli-tsc/tests/modules.rs` (`every_module_name_is_checked_and_imported_by_its_path`, `modules_whose_names_differ_only_in_case_are_two_modules`, `a_module_name_deeper_than_the_program_reads_is_checked_in_linear_time`) | INT-003 | Done |
| module-specifiers | relative import specifiers that upstream's `ModulePath::resolve_relative` accepts and the pin's Bundler resolution did not (D-101): a `.ts` or `.subm` extension, a trailing `/`; and `./util.js`, a directory index and a rooted path, which the pin resolved and upstream does not. Retired by INT-003: the program resolves by `ModulePath` (`modules`) | compiler-gap | none since INT-003; a specifier that names no module is the pin's TS2307. Tests: `crates/submilli-tsc/tests/modules.rs` (`a_relative_specifier_names_a_module_by_its_module_path`, `a_relative_specifier_names_nothing_else`) | INT-003 | Done |

## 3. Feature flags

Cargo features of the compiler, all off by default (D-010; generators,
overloads and symbols by D-021; Cargo features rather than per-compile options
by the operator's review O-48, so the API stays exactly upstream's). Off: the
dedicated diagnostic. On: the gate is lifted and the checker is exact pin
semantics. A feature may default on only once the runtime executes it and
lowering supports it.

| Cargo feature | Gates | Off diagnostic | Spec status | Owner | Status |
|---|---|---|---|---|---|
| `async` | `async` functions, arrows and methods, `await`, top-level `await`, `for await`, `Promise` as language machinery | STC0015 "Async functions and await are not enabled"; write synchronous code (stdlib calls return synchronously) | Deferred | PRF-001 | Planned |
| `namespaces` | `namespace`/`module` blocks, `global` augmentations | STC0006; use modules | Phase 2 (§2.12) | PRF-001 | Planned |
| `intersections` | intersections that are not of object types, e.g. branded primitives `string & { __brand: "Id" }`; intersections of object types are allowed without it and lowered to one object type (operator, O-50) | STC—; declare the combined interface | Phase 2 (partial) | PRF-001 | Planned |
| `generators` | `function*`, `yield`, `yield*`, generator methods; async generators also need `async` | STC0016; return an array, or write an `Iterable<T>` class with `iterator()` | Never (flag by D-021) | PRF-001 | Planned |
| `overloads` | overload signatures: bodiless signatures before an implementation, repeated method, call and construct signatures in interfaces and type literals | STC0018; one signature with a union or optional parameters, or distinct names | Never (flag by D-021) | PRF-001 | Planned |
| `symbols` | `symbol` and `unique symbol` types, `Symbol(...)`, well-known symbols, symbol-keyed properties and index signatures | STC0019; use string keys; `iterator()` replaces `Symbol.iterator` | Never (flag by D-021) | PRF-001 | Planned |
| `tagged-templates` | tagged templates, `String.raw` | STC—; call a function with the parts | — (O-55) | PRF-001 | Planned |
| `labels` | labeled statements, labeled `break`/`continue` | STC—; extract a function and `return` | Never in spec (O-56) | PRF-001 | Planned |
| `object-accessors` | `get`/`set` in object literals | STC—; use a class or a field | — (O-62) | PRF-001 | Planned |
| `generic-closures` | generic function expressions, nested generic functions, generic call signatures | STC—; declare a top-level generic function | — (O-63) | PRF-001 | Planned |
| `class-values` | construct signatures, classes as values | STC—; pass a factory function | — (O-64) | PRF-001 | Planned |
| `tuple-rest` | rest elements in tuple types | STC—; use an object with an array field | — (O-65) | PRF-001 | Planned |
| `enum-forms` | mixed enums, reverse mapping | STC—; use separate enums, or a lookup | — (O-66) | PRF-001 | Planned |
| `nested-classes` | class expressions, classes below top level | STC—; declare the class at top level | — (O-68) | PRF-001 | Planned |
| `using` | `using`, `await using` (needs `symbols`; `await using` needs `async`) | STC0017; use `try`/`finally` | — (O-88) | PRF-001 | Planned |
| `template-index` | template-pattern index signatures | — (allowed without a feature, D-082) | — (O-89) | — | Dropped |
| `intrinsic-values` | `JSON.parse`, `JSON.stringify` and `assert` used as values | STC0024; call them directly | — (O-97) | PRF-009 | Planned |
| `regex-features` | regular-expression syntax the runtime's engine does not execute: lookahead, lookbehind, backreferences, Annex B escapes, the `d` and `v` flags (row regex-features) | as row regex-features; rewrite without the construct | — (O-115) | PRF-009 | Planned |
| `record-keys` | generic `Record<K, V>` keys that do not resolve to a key domain at the use (row record-key-normalization; number keys are allowed without it since D-082) | as row record-key-normalization; upstream plans them (SUB-2156) | — (operator, O-46) | PRF-007 | Planned |

Allowed without a feature (operator, O-50 and O-51; the utility types are declared as TypeScript's library does, D-111): intersections of
object types, and type operators (mapped, conditional, template-literal and
indexed-access types, `keyof`, and the utility types built on them such as
`Partial`, `Pick`, `Omit`, `ReturnType`) wherever they are sound. Lowering
resolves each executable use to a concrete runtime `Type` (`Partial<User>`
becomes an object type with optional fields). A sound use the existing
`TypedAst` cannot express (for example a `Partial<T>` that stays generic)
needs a `TypedAst` extension, proposed as contract row CD-004 and used only
after the operator approves its exact shape (INT-005). Upstream represents
most of these since `57029ce4` (SUB-2142): `Type::KeyOf`, `Type::IndexedAccess`
and the utility types over type parameters as prelude `AliasRef`s, lowered
like a type parameter. INT-005 uses them, and CD-004 remains only for what
they cannot express: user-written mapped and conditional types (and `infer`)
that stay generic, intersections that do not normalize, `Awaited`,
`InstanceType`, `ConstructorParameters` and generic `Record` keys (D-127).

With a feature on, lowering must normalize every executable use to a runtime
`Type` (the typed AST has no intersection, mapped or conditional type); a use
it cannot normalize is an error (INT-005). Until the runtime can execute a
flagged feature, its lowering reports that the runtime does not support it
yet, naming the flag: an error, never a crash or a partial `TypedAst`. What
each flag needs before it can default on:

- `async`: an async runtime (the spec defers it to Component Model async).
- `generators`: generator objects lowered onto the runtime's `Iterator<T>`
  protocol, and a prelude `Generator<T>` the checker can use.
- `overloads`: calls lowered to the implementation signature after the
  checker resolves the overload, and `PackageDeclaration` support for
  overloaded exports (`ValueKind::Function` has one signature today).
- `symbols`: a prelude `Symbol`, symbol keys in the runtime's object layout,
  and a decision on how `Symbol.iterator` relates to the named `iterator()`
  protocol.
- `namespaces`, `intersections`: lowering to existing runtime types
  (namespaces to mangled names, intersections by normalization).
- `regex-features`: the runtime's regex engine executing these constructs
  (SUB-2078); no `TypedAst` extension and no lowering change, so the feature
  can default on as soon as the engine ships.
- `record-keys`: generic keys resolved at concrete uses (number keys need
  nothing: the runtime lowers them since `aa95aef0`, D-082).
- `tagged-templates`, `labels`, `object-accessors`, `generic-closures`,
  `class-values`, `tuple-rest`, `enum-forms`, `nested-classes`: a `TypedAst`
  extension (approved through `docs/contract-divergences.md` CD-008, gated by
  the same Cargo feature) and runtime support (EXT-001).

## 4. Declarations and initialization

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| required-initializer | a **module-level** `let n: T;` without an initializer when `T` excludes `undefined` (even if assigned later). A local one is accepted and checked by TypeScript's definite assignment (TS2454: every path to a read assigns it), as the runtime does since `64c48448` (D-083, revises O-02); PRF-002 checks that the runtime and the pin agree on reads inside closures, which TypeScript treats as assigned, and records any difference as its own row | strict | RT "`let` declaration requires an initializer" (module level); repair `let n: T = <value>;` or `let n: T \| undefined;` | PRF-002 | Planned |
| definite-assignment-assertion | `let x!: T` | strict | STC—; initialize it | PRF-002 | Planned |
| any-ban | explicit, implicit and contextual `any`, `any` type arguments, `any` from declarations (`any` stays internal for recovery) | strict | RT "`any` is not supported"; use a concrete shape, an interface, or `unknown` | PRF-002 | Planned |
| no-evolving-any | `let xs = []`, `let b = null`: evolving types as TypeScript wherever flow analysis proves the type; otherwise `xs` is `unknown[]` and `b` is `null`, instead of TypeScript's implicit `any` (operator, O-05) | model | — | PRF-002 | Planned |
| annotations-required | required return, parameter and field annotations (the runtime's rule) | keep | inferred as TypeScript does (operator, O-06), including `main`'s return type (D-084) | — | Dropped |
| void-position | `void` only as a return type | strict | STC—; use `undefined` | PRF-002 | Planned |
| static-field-init | a static field needs an initializer and cannot be optional | strict | RT "a static field must be initialized" | PRF-008 | Planned |
| update-write-soundness | `++`, `--`, `x = x + 1` on literal-typed storage (D10) | strict | STC—; widen the annotation to `number` or `bigint` | PRF-003 | Planned |
| mutable-function-binding | assigning to a function declaration's binding (D9) | keep | TS2630, as the pin | — | Done |
| reserved-namespace | `namespace` as a binding name | strict | RT; rename (`ns`) | PRF-001 | Planned |
| nested-function-tdz | a nested function called before a `let` or `const` it reads is declared: `function f() { return x; } f(); let x = 1;` checks in TypeScript and throws `ReferenceError` at run time (as in JavaScript); the spec makes it a compile error | strict | TypeScript's behavior until the operator decides (D-173, D-174; was §15 `tdz`'s clause, the research note's `declaration-order`). Rejected by the operator 2026-11-11 (O-119, D-176): TypeScript's behavior stays; the run time throws `ReferenceError` as JavaScript does. The back end's evidence: `codegen/init_guard.rs` (a module-level `let`, `const` or class read before its declaration has run throws `ReferenceError`) and `function_emitter/binding_cells.rs` (a captured local not yet initialized); a run test of the top level in INT-014 (parity `tests/lowering/69_reference_error.ts`: a top-level function that reads a later `let` before its declaration has run throws `ReferenceError`; a global whose type is an interface of static dispatch is the exception, row `static-binding-tdz`, a runtime row, script 80), of closures in INT-006 | — | Dropped |

## 5. Operators, equality and conditions

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| eq-null | `x == null`, `x != undefined` (RT: `==` is `===`, so it does not match the other nullish value) | strict | RT "`x == null` does not also match `undefined`"; write `x === null \|\| x === undefined` | PRF-003 | Planned |
| loose-eq-as-strict | other `==`/`!=` are checked and narrow exactly as `===`/`!==` (D5) | model | — | PRF-003 | Planned |
| plus-no-coercion | `+` between a string and any other value | keep | accepted as TypeScript (operator, O-12); lowering converts the non-string operand with the runtime's `ToString` intrinsic, and any difference from JavaScript's conversion (objects) becomes a `docs/divergences.md` §12 row | INT-006 | Dropped |
| relational-same-type | `<`, `>`, `<=`, `>=` only on number/number or string/string | strict | RT "`<` not defined for `bigint` and `number`" | PRF-003 | Planned |
| unary-numeric | unary `-` only on number or bigint; unary `+` also on string | strict | RT "unary `-` not defined for `string`" | PRF-003 | Planned |
| unknown-condition | `unknown` as a condition or an operand of `&&`, `\|\|`, `!` | keep | accepted as TypeScript (operator, O-15): the true branch narrows to `{}`, lowered as the runtime's existing `Object {}`; codegen's dynamic truthiness test already handles `Unknown` | INT-006 | Dropped |
| homogeneous-arrays | array literal elements with different types | keep | the union element type is inferred as TypeScript does (operator, O-16) | — | Dropped |
| to-string-shape | a `toString` or `toJson` member whose signature is not `(): string` is allowed, but string conversion and `JSON.stringify` do not use it, and it gets a warning; with the `overloads` feature on, a `(): string` overload is the one conversion uses (operator, O-17). The row is about a member a type declares, which gets the warning; a value whose member no type states is no case of it: `String(JSON.parse("{\"toString\":1}"))`, where JavaScript throws a `TypeError` and the back end gives `[object Object]`, is an upstream defect, row `to-string-not-callable` (D-197, which corrects D-196's reading of this row). Lowering must keep codegen from treating it as the conversion method (a rename in lowering, or a runtime change through a contract row) | model | warning: "`toString(radix: number)` is not used by string conversion, which calls `toString()`" | PRF-008 | Planned |
| no-function-type | no `Function` type; `typeof x === "function"` keeps `unknown` | strict | STC— | PRF-003 | Planned |
| throw-error-only | `throw` takes an `Error` value only (D8, operator O-19) | strict | RT; `throw new Error(...)` | PRF-003 | Planned |

## 6. Type relations

Each is a hook in the relater that can only turn a relation from true to false
in `submilli` mode (PRF-004). Hook sites are listed in PRF-000's hook table.

| ID | Rule | Class | Repair | Owner | Status |
|---|---|---|---|---|---|
| array-invariance | mutable arrays and generic containers are invariant; readonly ones covariant | strict | declare the target `readonly T[]` or copy | PRF-004 | Planned |
| writable-member-invariance | a writable property relates invariantly | strict | declare the target property `readonly` or copy | PRF-004 | Planned |
| readonly-member-view | a readonly source member does not relate to a mutable target member | strict | declare the target readonly | PRF-004 | Planned |
| method-parameter-variance | method parameters are contravariant, as function parameters | strict | widen the parameter or wrap the callback | PRF-004 | Planned |
| callback-return-variance | callback results under methods compare covariantly only | strict | — | PRF-004 | Planned |
| union-member-write | no write through a union-typed receiver (RT: no single field layout) | strict | RT "cannot assign to `f` through `A \| B`"; narrow to one member first | PRF-004 | Planned |
| empty-object-type | `{}` and `{}`-typed values do not relate to `object` | strict | add a member or annotate | PRF-004 | Planned |
| primitive-object-view | a primitive does not relate to a non-empty object type (`string` to `{ length?: number }`) | strict | pass `{ length: s.length }` | PRF-004 | Planned |
| branded-primitive-object-view | `{ b?: number } & string` does not relate to object types; no writes through brands | strict | keep the branded type | PRF-004 | Planned |
| primitive-weak-comparability | primitive versus all-optional object comparisons | strict | — | PRF-004 | Planned |
| nominal-classes | class instance types are nominal | strict | construct the class | PRF-004 | Planned |
| nominal-enums | enum types are nominal; `number` is not assignable to a numeric enum | strict | use the member | PRF-004 | Planned |
| nominal-method-interfaces | interfaces with methods are nominal; an object literal is typed as the interface it is written for (D17) | strict | implement the interface with a class or annotate the literal | PRF-004 | Planned |
| optional-member-width | a source must declare every optional member of the target (T2; re-evaluate now that `exactOptionalPropertyTypes` is off, D4) | strict | declare `a?: T` | PRF-004 | Planned |
| generic-limits | `never` as a type argument; `typeof` of a binding's own parameter; tuple index must be a numeric literal (`keyof T` on a type parameter is allowed since D-127: upstream has `Type::KeyOf` at `57029ce4`) | strict | RT "`never` cannot be used as a type argument" | PRF-004 | Planned |
| generic-defaults | type-parameter defaults (`<T = string>`) are TypeScript's. On an exported declaration `GenericParameters` cannot carry a default to a consumer (upstream rejects every default, "generic type parameter defaults are not supported"): where TypeScript's meaning needs the default in the declaration, INT-007 proposes the `PackageDeclaration` extension (a `Proposed` row of `docs/contract-divergences.md`), and an exported default is `not-lowered` until it is approved and built | reject (runtime-gap) | write the type argument at each use of the exported declaration. Dropped by D-190: the back end is no reason to refuse. The construct is lowered as TypeScript means it when INT-007 reaches it (`not-lowered` until then), and if the back end rejects the tree or runs it unlike JavaScript, that is a `runtime` row (§12) with its upstream issue and a ledger entry | INT-007 | Dropped (D-190) |
| rest-and-overrides | rest parameter types written as arrays; rest function types only satisfied by rest functions of the same arity; overrides declare every inherited parameter | strict | RT "rest parameter type must be an array" | PRF-004 | Planned |
| setter-only-read | a property with only a setter read as a value, or as a member of a readable type: `class W { set w(v: number) {} } const n = new W().w;` is `number` to TypeScript and `undefined` at run time (I-036) | strict | TypeScript's behavior until the operator decides; the proposal: "property `w` is write-only (no getter)". Approved by the operator 2026-11-11 (O-120, D-176): the proposal; until it is built, TypeScript's behavior | PRF-008 | Planned |
| relation-depth | a type nested more than 100 levels: the pin's relation answers "maybe" there (`relater.go`, `len(r.sourceStack) == 100`) and takes it as related, so `function g(): () => () => … number { return g; }` (102 levels) checks and `main` returns a function as a number (`"[object Function]1"`); D-165 refused such types in the lowering, reverted by PRF-011 as a soundness rule with no operator decision | strict | TypeScript's behavior (accepted, lowered: `a_type_deeper_than_the_relation_relates_lowers_as_the_pin_checks_it`; the back end runs a type of 511 levels, the parity crate's `limits.rs`) until the operator decides; the proposal: an error at the type deeper than 100 levels. Approved by the operator 2026-11-11 (O-121, D-176): the proposal; until it is built, TypeScript's behavior | PRF-004 | Planned |

## 7. Narrowing

A post-pass compares the pin's narrowed type at each read with what the rule
allows and reports on a difference; the flow walk stays exact (PRF-005).

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| captured-reassignment | a variable a closure reassigns holds no narrowing (RT is stronger than T2's captured-call invalidation) | strict | RT "a variable a closure reassigns cannot hold a narrowing — bind `captured` to a `const` first" | PRF-005 | Planned |
| stable-predicate-reference | predicate and assertion calls narrow only stable references; elements are not narrowable | strict | RT "bind `elems[0]` to a `const` first" | PRF-005 | Planned |
| closure-assignment-extent | a closure created by an assignment's own value reads the declared type | strict | STC— | PRF-005 | Planned |
| declared-never-calls | only callees annotated `never` end the flow | strict | annotate `: never` | PRF-005 | Planned |
| self-referencing-iife | a named IIFE that references itself while using outer bindings | strict | declare the function separately | PRF-005 | Planned |
| getter-narrowing | a guard does not narrow later getter reads | strict | read the getter into a `const` | PRF-005 | Planned |

Dropped from T2 (D6, D5): `object-equality-narrowing` (RT `===` is structural,
so TypeScript's narrowing is sound there; whether it is where one object can
have two unrelated shapes is the fixture differential's proposal
`narrowing-equality-overlap`, which PRF-011 classifies, D-170) and
`loose-equality-coercion` (replaced by `loose-eq-as-strict`).

## 8. Assertions, casts and predicates

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| checked-as | `expr as T`: proven upcasts are free; other casts carry a runtime check (`Cast.check`) that throws a catchable `TypeError` | runtime | — | PRF-006 | Planned |
| cast-targets | casts to targets the runtime cannot test: classes, interfaces with methods, recursive interfaces, callable shapes, accessors | strict | RT "recursive interface types aren't supported as `as` targets" | PRF-006 | Planned |
| cast-erased | casts to utility types, `keyof T` and `T[K]` over type parameters, and to string mappings (`as Partial<T>`, `as keyof T`, `as Uppercase<string>`), and checked calls with such type arguments (`r.json<keyof T>()`) | reject (runtime-gap) | RT "generic type parameters are erased at runtime", "string mapping types have no run-time check"; lifted by upstream SUB-2152. Casts built from type parameters alone (`as T`, `as T[]`, `as { v: T }`, `as T \| null`) are allowed: upstream's codegen tests a `T` leaf with the caller's descriptor (SUB-2151); INT-006 confirms it through the parity crate, or they join this row (D-127) | PRF-006 | Planned |
| unsound-assertion | a double assertion through `unknown`, e.g. `x as unknown as T` | keep | allowed (operator, O-41): `as unknown` is a free upcast and `as T` a runtime-checked cast, so it is sound | — | Dropped |
| non-null | `x!` is a runtime check that throws `TypeError` | runtime | — | PRF-006 | Planned |
| user-predicates | a user type predicate's body must narrow its parameter to the predicate type statically (D18) | strict | RT "type-guard return value does not narrow parameter X to Y" | PRF-006 | Planned |
| suppression-directives | `@ts-ignore`, `@ts-expect-error`, `@ts-nocheck` suppress nothing and produce a warning (D11) | strict | STC0022 (warning) "Diagnostic suppression directive '{0}' has no effect; fix the reported errors" | PRF-002 | Planned |

## 9. Indexing, records and arrays

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| array-index-type | `arr[i]` on arrays, tuples and strings has type `T` | keep | typed as TypeScript with `noUncheckedIndexedAccess` off, the pin's default; what a missing element does at run time is row missing-value (D-098, revises O-44) | — | Dropped |
| record-read-undefined | a read through an index signature or a `Record` has type `V \| undefined` | keep | Dropped: typed `V` as TypeScript with `noUncheckedIndexedAccess` off, like arrays, as the runtime's SUB-2148 does; a missing key is row missing-value (D-098, revises O-45) | — | Dropped |
| missing-value | an index read of a missing element or key (an array, a tuple, a string, a `Record` or index signature, a regex match group that did not take part) is decided where it is checked or read (the runtime's SUB-2148, shipped in `a9892b55`): a check the read reaches, directly or through a local that holds it (`??`, `\|\|`, `!`, `typeof`, `===` and `!==` against any value, a test in `if`, `while`, `for` or `?:`, `&&` in a test or on the left of `\|\|`, a `switch` discriminant unless its cases cover every value with no `default`, the base of `?.`), takes its missing path; a read into a place whose declared type names `undefined` (a `\| undefined` return, an optional or `\| undefined` parameter, a built-in's included and generic ones as instantiated, an optional field, an assignment to a variable, field, element or global whose type names `undefined`, module-level and class-field initializers, annotated parameter defaults; never a type with `unknown`, never a return type that is only contextual) gives `undefined`; a read whose own type admits `undefined` never misses. A local holds a maybe-missing read when it is an unannotated function-local binding or its type names `undefined` (tsc narrows it to `T`), and each use decides it: the read throws exactly where tsc's type at the use excludes `undefined` (proposed to upstream as the answer to SUB-2155's open question; upstream's answer governs). Every other read, a `return` included, throws `MissingValueError`. Captured locals, parameters, globals and fields never hold one (row missing-read-storage). Checking is the pin's: no check is removed or warned about. Where upstream's checker misses a check this row names (its "Known gaps", SUB-2155), this compiler follows the row and records a parity exception. Lowering retypes and lists the reads as upstream does (`widened_missing_reads`, `widened_bindings`, `maybe_missing_locals`, `missing_reads_undefined`, which the contract crate mirrors since INT-012; INT-010, D-126); the global scope types a match group read `string`, as upstream's checker does (INT-012) | runtime | `MissingValueError` with upstream's texts: "index 5 is out of range for `parts` (length 1); use `parts[5] ?? …` for a default, or `parts.at(5)` to count from the end", "key \"u42\" is missing from `byId`; use `byId[key] ?? …` or check `key in byId` first", "group N of `m` did not take part in the match; use `m[N] ?? …`", "`v` is missing: `byId[id]` on line L found no value" | INT-010 | Planned |
| missing-read-storage | a read that may miss, stored into a field, a module-level binding or a parameter whose type names `undefined`, keeps `undefined` in that place's flow type: no assignment narrowing to `T` there, since codegen keeps no present flag for such a place (upstream SUB-2148 "As built"); TypeScript narrows, which reads `undefined` at `T`: `const xs: number[] = []; const o: { v: number \| undefined } = { v: 0 }; o.v = xs[0]; const s: string = o.v.toFixed(0);` type checks (the pin narrows `o.v` to `number` at the assignment) and throws `TypeError: Cannot read properties of undefined` at run time | strict | upstream's "expected `T`, got `T \| undefined`"; check the place before using it (D-127). A soundness rule with no operator decision (it was a planned runtime gap, which D-190 ends): `Proposed` (rule 4, D-191). TypeScript's behavior until the operator decides: the place narrows on assignment; if the back end then reads a missing value at `T` unlike JavaScript, INT-010 records the `runtime` row | INT-010 | Proposed |
| class-generic-key | `c[k]` on a class instance with a key typed by a type parameter (`K extends keyof C`): upstream's codegen reads by name only for structural and erased receivers | runtime-gap | RT "cannot index into non-array type `C`"; type the receiver by an interface. Lifted by upstream SUB-2158 (D-127). Dropped by D-190: the back end is no reason to refuse. The construct is lowered as TypeScript means it when INT-006 reaches it (`not-lowered` until then), and if the back end rejects the tree or runs it unlike JavaScript, that is a `runtime` row (§12) with its upstream issue and a ledger entry | INT-006 | Dropped (D-190) |
| dynamic-object-index | objects index only by a string literal or a finite union of their keys | strict | RT "objects can only be indexed by a string literal or a finite union of their keys"; annotate `Record<string, V>` | PRF-007 | Planned |
| record-key-normalization | `Record<K, V>` keys: `string`, `number`, finite string and number literal unions, string and numeric enums, template-literal patterns (D-082); generic keys must resolve at the use (Cargo feature `record-keys` accepts them as TypeScript does) | strict | RT "unsupported Record key type" | PRF-007 | Planned |
| index-variance | mutable index signatures relate invariantly, readonly ones covariantly | strict | — | PRF-004 | Planned |
| match-array-write | an index write into a regex match array (`m[1] = "x"`) | reject (runtime-gap) | was the internal file's `readonly [n: number]: string` (D-131): TS2542; its only evidence was upstream's checker (`typechecker/infer/stmt.rs:2155` at `88625380`), its front end. Reverted by deleting the `readonly` INT-012 added (D-174): a write is TypeScript's. If the back end cannot run it, INT-006, which lowers index writes, records a runtime gap with the evidence. Test: `crates/submilli-tsc/tests/global_scope.rs` (`a_match_array_is_typescripts_array_of_strings`) | INT-006 | Dropped (D-174, PRF-011) |
| match-array-elements | the elements of a regex match array: TypeScript's library types them `string` (`interface RegExpMatchArray extends Array<string>`), where a group that did not take part is `undefined` at run time, as in JavaScript: `for (const g of "a".match(/(b)?a/)!) { g.length; }` checks and reads `undefined` (index reads are D-098's `string` with a missing value, row `missing-value`) | strict | TypeScript's typing until the operator decides (D-174; INT-002 and INT-012 had typed them `string \| undefined` from upstream's `Type::regexp_element`); the proposal: elements `string \| undefined` for iteration, spread and the array methods. Test: `a_match_array_is_typescripts_array_of_strings`. Approved by the operator 2026-11-11 (O-122, D-176): the proposal; until it is built, TypeScript's behavior | PRF-007 | Planned |
| tuple-index-write | indexed writes into a tuple with a literal index | keep | allowed, with a `TypedAst` and codegen addition (operator, O-90; CD-010) | INT-006 | Planned |
| tuple-mutators | a tuple's length-changing methods: `const p: [number, string] = [1, "a"]; p.push(2); p.pop();` check in TypeScript, which keeps the tuple's length, so a later `p[1]` is `string` where the run time may hold another value or none (found by the INT-002 review, D-122; formerly I-029) | strict | TypeScript's behavior until the operator decides; the proposal: upstream's "cannot call `push` on tuple". Approved by the operator 2026-11-11 (O-123, D-176): the proposal; until it is built, TypeScript's behavior | PRF-007 | Planned |

## 10. Modules and packages

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| static-esm | only static ES modules: a relative specifier names a module of the package by `ModulePath` (`resolve_relative`; a script has none), any other a package of the compile by its exact name (`submilli:*`, `@org/name`, `@mcp/server`; a pattern or rooted name too, I-031, D-138; but `@types/…`, row `types-scope`); nothing else resolves: no `node_modules`, `package.json`, `@types`, directory index, extension probe or JSON, in the API and the command line alike (I-053, D-139); `submilli:prelude` is in scope, not imported (row `prelude-import`) | strict | the pin's TS2307 "Cannot find module" (TS2591 for a Node built-in name); listing the packages loaded is DIA-002's hint. Tests: `crates/submilli-tsc/tests/modules.rs` (`a_relative_specifier_names_a_module_by_its_module_path`, `a_relative_specifier_names_nothing_else`, `a_script_has_no_module_to_import`, `a_bare_specifier_names_a_package_by_its_exact_name`, `a_node_module_name_is_no_package`, `a_package_of_any_name_is_imported_by_its_exact_name`, `a_rooted_package_is_named_from_every_file`), `tests/submilli_tsc.rs` (`check_resolves_imports_by_module_path_and_package_name`, `check_imports_no_declaration_file_and_writes_directories_in_their_case`; a declaration file the command line names, or a `/// <reference path>` names, is checked as the pin checks it: `check_checks_a_declaration_file_as_the_pin_does`, the refusal of D-139 and D-142 reverted by D-174). Basis: O-111 | INT-003 | Done |
| prelude-import | `submilli:prelude` is no module a program imports: the pin's TS2307, where upstream binds its declaration (`import * as P from "submilli:prelude"`, a named import of an internal helper; a public name collides, "duplicate declaration") (D-140) | strict | the pin's TS2307. Test: `crates/submilli-tsc/tests/modules.rs` (`a_bare_specifier_names_a_package_by_its_exact_name`) | INT-003 | Done |
| types-scope | a package named `@types/…` (a legal scoped name upstream: org `types`) is not imported: the pin reads the specifier as a TypeScript declaration package before it looks for a module (TS6137 "Cannot import type declaration files"), where upstream binds it as any package (D-141) | strict | the pin's TS6137 (its suggestion names the package without the scope, which the compile need not have; the hint is DIA-002's, I-059). Test: `crates/submilli-tsc/tests/modules.rs` (`a_package_of_the_types_scope_is_the_pins_declaration_package`) | INT-003 | Done |
| entry-visibility | a package's public API is the export set of `src/lib.ts`; other files' exports are package-internal: a dependency's declaration exports its root module's values and types, and the types of its other modules (`runtime_types`) only name its signatures (INT-002's rendering; tested by INT-003) | rule | the pin's TS2305 "Module has no exported member"; naming the entry file is DIA-002's hint. Test: `crates/submilli-tsc/tests/modules.rs` (`a_dependencys_internal_types_are_not_importable`) | INT-003 | Done |
| type-only-transitive | transitive packages are type-only; importing from one is an error: any specifier of a source that is not relative (import and export declarations, import types and `import()` calls) and names a type-only package (D-136; an `export … from` too, which upstream accepts and drops, I-055); its types still resolve through the dependency that names them, and a type-only package's module declares no values (importing a value is also the pin's TS2305) | strict | STC0028 "package `x` is not a dependency of `p`" with upstream's help (add the dependency), at the specifier. Test: `crates/submilli-tsc/tests/modules.rs` (`an_import_from_a_type_only_package_is_an_error`) | INT-003 | Done |
| test-visibility | `tests/*.test.ts` may import its package's non-entry modules (D-017) | keep | upstream adopted this after `e983a4f3` (`PackageSurface::WithTestModules`, `PackageTestSurface`), so it is upstream behavior, not a divergence. Here upstream's owner-aware script inference, crate-private as upstream's (`typechecker::infer::infer_with_transitive_for_owner_checked` with `TestModules`, D-150): a relative specifier of the test file names its owner's module at the path `resolve_relative` gives against the test's own path (`tests/paths.test`) when that path is below `src/` and is not `src/lib`, each module a module file of its exports whose types re-export their one place, so a test module's class is the owner's; anything else names nothing, the pin's TS2307 (upstream's refusal messages are DIA-002's hints, D-140), and a name the module does not export is the pin's TS2305; the owner sees its own `finalizer` export, every other consumer none. Tests: `crates/submilli-tsc/src/typechecker/infer/tests.rs` | INT-013 | Done |
| default-import-namespace | `import x from "pkg"` binds the package's namespace: the operator's O-74 (`import x from "pkg"` keeps the runtime's namespace meaning; there are no default exports), for a package only (D-176). `import { default as d }` of a package names a value or type keyed `default`, which its module exports (I-039), and only that: with none it is the pin's TS2305, where the pin gives a package, a declaration file as the global scope renders it (D-009), a synthetic default (TypeScript's assumption of a CommonJS module, which no package is, D-171). A relative specifier names a TypeScript module of the package and has TypeScript's meaning: a default import of a module of no `export default` is the pin's TS1192 (I-049), in a package and, for the owner's modules, in its tests, where a rendered module stands for the source module (D-179). Hook `hook_default_import_namespace` (D-144, narrowed by INT-014) | relax | — . Tests: `crates/submilli-tsc/tests/bindings.rs` (`a_default_import_binds_the_packages_namespace`, `a_default_import_of_a_relative_module_is_typescripts`, `a_dependencys_value_keyed_default_is_imported_by_name`, `a_named_import_of_default_names_an_export_default_only`); both modes: `bindings::tests::a_default_import_binds_a_namespace_in_submilli_mode_only`, `a_named_import_of_default_names_an_export_default_only_in_submilli_mode`; a test's import: `typechecker::infer::tests::a_tests_default_import_of_its_owners_module_is_typescripts_error` | INT-014 | Done  |
| prelude-import-noop | the operator's O-110 (keep upstream's behavior; D-170 narrows it to the rule upstream documents, spec §1.10: "Importing a prelude namespace under its own name (`import { Temporal } from "temporal"`, `import * as Temporal from "temporal"`, any unresolved specifier) is accepted as a no-op": the specifier names no package of the compile (the type-only ones included, so such an import of one is STC0028) and is not relative (a relative specifier names a module of the package, §2.4; a script has none), and every name the import binds is a prelude namespace's (the prelude's and the host packages' `namespaces`, and `JSON`) under its own name: unaliased named imports (not an empty list), or a namespace or default import's local name (D-171). Each name is the global of its name (hook `hook_prelude_import_noop`, D-146), so nothing is `any`. The pin's checks of an import stay: a forgiven name imported twice or declared beside the import is TS2300 or TS2440; a package module's export list naming a forgiven name is STC0033, as the import is a no-op, so the name is a global, which TypeScript cannot export either (TS2661). "Aliasing one (…) is an error": `{ Temporal as T }` and `* as T` stay the pin's TS2307 (a hint is DIA-002's); so do default and named bindings together, which the spec does not support. Basis: O-110, as narrowed by D-170) | relax | — . Tests: `crates/submilli-tsc/tests/bindings.rs` (`an_import_of_a_prelude_namespace_does_nothing`, `an_import_of_a_prelude_namespace_that_binds_another_name_is_not_forgiven`, `a_prelude_namespace_import_of_a_package_is_no_forgiven_import`, `the_runtimes_forgiven_prelude_imports_check_clean`, `a_forgiven_prelude_imports_names_are_checked_as_imports`, `a_forgiven_prelude_import_is_no_export`, `a_forgiven_prelude_import_keeps_the_pins_grammar_checks`), `tests/submilli_tsc.rs` (`check_reports_an_export_of_a_forgiven_prelude_import`); both modes: `bindings::tests::a_prelude_namespace_import_does_nothing_in_submilli_mode_only`, `a_forgiven_prelude_import_is_no_export_in_submilli_mode_only`, `an_import_of_a_type_only_package_is_no_forgiven_import_in_either_mode` | INT-013 | Done |
| package-config | a package's `config` module (`src/config.ts`) is compiled with the install-time overrides substituted for its values, as upstream's `compile_package_configured` does (`parse_config_module`, PR #256, which substitutes tokens before its parse and its inference) | rule | upstream's `package_config` errors; split from `ambient-declarations` by INT-013 (D-149): this compiler's inference takes parsed trees, so the substitution is the integration's | INT-009 | Planned |

## 11. Prelude and standard library

| ID | Rule | Class | Notes | Owner | Status |
|---|---|---|---|---|---|
| curated-prelude | the runtime's prelude, host, standard-library and dependency `PackageDeclaration`s are the whole global scope and the truth for it; no `lib.*.d.ts` and no JavaScript target exist in the product (D-025, O-113); a caller's prelude or host declaration named as one of the pin's checker's own names (`Function`, `Symbol`, ..., `JSON`, `assert`) is not in scope, which the runtime's declarations never do (D-117). The declarations are rendered as declaration source with an internal file of what the pin's checker needs and what upstream's checker knows of the prelude (D-104, D-105). The command line checks with them as the API does (INT-011, D-129) | model | D-009, D-025, D-104, D-105, D-129; tests: `crates/submilli-tsc/tests/global_scope.rs` (`a_script_checks_against_the_runtimes_real_declarations`, `the_prelude_is_the_global_scope_and_no_typescript_library_is`), `global_scope/round_trip_tests.rs`, `crates/submilli-tsc/tests/submilli_tsc.rs` (`check_uses_the_runtimes_declarations`, `check_loads_no_typescript_library`) | INT-002, INT-011 | Done |
| product-intrinsics | `JSON.parse`, `JSON.stringify`, `assert` and `BigInt.fromString` have the runtime's types: `parse` returns `unknown` and takes no type arguments; `stringify`'s replacer is only `null`/`undefined`. By default they are call-only; the Cargo feature `intrinsic-values` (off) lets them be passed as values (operator, O-97; CD-008) | strict | STC0024 "Compiler intrinsic '{0}' must be called directly" | PRF-009 | Planned |
| json-stringify-result | `JSON.stringify(v)` is `string` to TypeScript and `undefined` at run time when `v` is a function or `undefined`: `const u: unknown = main; const s = JSON.stringify(u); s.length` type checks and reads a member of `undefined`. Proposal: type the call `string \| undefined` where `v`'s type may hold such a value (`undefined`, `void`, `unknown`, a type parameter, a function type, a constructor), and `string` otherwise: upstream's rule (`json_stringify_may_return_undefined`, `typechecker/infer/expr.rs` at `88625380`), which its back end runs (`emit_stringify`) | strict | A soundness rule with no operator decision: `Proposed` (rule 4, found by INT-014, D-183). TypeScript's behavior until the operator decides: the call is typed `string` and lowers with any value (no call is refused, D-190); the back end at the pin stops the program where the value has no JSON text (the `runtime` row `json-stringify-undefined`, SUB-2190). Upstream decided after the pin (SUB-2190) to type the call `string` and to throw a named error there, which is not JavaScript's `undefined` either: approving this row, or a row for upstream's rule, is the operator's | PRF-009 | Rejected (operator, 2026-11-12, D-198): the call keeps TypeScript's `string`, and the run throws a named error where JavaScript gives `undefined` (O-126, SUB-2262) |
| typed-json-slot | a direct `JSON.parse(…)` call, or a `submilli:http` `response.json()` call, whose value is written into a slot with a declared type (an annotated `let`/`const` initializer, an assignment to a binding with a declared type, an argument for a typed parameter, a `return` in a function with a declared return type) is checked as `value as T`: the same run-time check (`Cast.check`) and the same `TypeError` on a mismatch, naming the slot. Only the direct call: an `unknown` held in a variable and then written to a typed slot stays an error. Follows the runtime's SUB-1898 (D-085, O-114); if upstream ships a different slot list, follow upstream's | model | TypeScript accepts these because the calls return `any`; the run-time check makes it sound. Cast targets the runtime cannot test stay rejected (row cast-targets) | PRF-009 | Planned |
| named-iterator-protocol | `for-of` works over `Iterable<T>` (`iterator(): Iterator<T>`) and `Iterator<T>` from the prelude; with the `symbols` feature off there is no `Symbol.iterator` (D22) | relax | needs a hook in iteration-type resolution. The prelude's built-in receivers (`Array`, `String`, `Uint8Array`, `Map`, `Set`, the read-only views) iterate since INT-002 through an internal `[Symbol.iterator]` (D-105); an `Iterator<T>` value and a user class with `iterator()` wait for the hook (test `iterating_an_iterator_value_waits_for_the_named_iterator_protocol`) | PRF-009 | Planned |
| iterable-arity | `Iterable<T>` accepts two more type arguments, which it ignores: the pin enables its iteration protocol only with a global `Iterable` of three type parameters, so the prelude's renders with two unused defaulted ones (D-105); it also makes the pin's iteration of a value of the prelude's `Iterable` work in every iteration context, so `const [a] = it` is accepted where upstream rejects it (I-032, PRF-009's hook) | relax | upstream counts `Iterable`'s arguments; no program upstream accepts changes. Test: `crates/submilli-tsc/tests/global_scope.rs` (`iterable_takes_the_pins_type_arguments_too`) | INT-002 | Done |
| typed-multi-catch | `catch (e: Sub) {} catch (e: Base) {}`: typed and multiple catch clauses, dispatched on the nominal class; a later clause made unreachable by an earlier one is an error | relax | a parser extension; RT "unreachable `catch` clause" | PRF-009 | Planned |
| catch-binding-error | an untyped `catch (e)` binds `e: Error` (D8, operator O-19; sound because only `Error` values can be thrown) | model | — | PRF-009 | Planned |
| no-reflection-members | as the prelude declares at the pin (D-107): `Object`'s members are `toString` and `toJson`, which TypeScript gives every object type (row `object-members` is `Dropped`, D-174); a function has `length` and no `name`; no wrapper objects (`new Number(1)`); primitives keep `valueOf` (the pin's prelude declares it) | strict | use `Object.hasOwn`. Test: `crates/submilli-tsc/tests/global_scope.rs` (`reflection_members_are_the_preludes`) | INT-002 | Done |
| object-members | upstream gives the prelude `Object`'s `toString` and `toJson` to an object type and to `Object` (`interface_routing`), both to a class instance (vtable slots 0 and 1), `toString` only to an interface of `VTable` dispatch that is not a runtime interface with methods (`undeclared_interface_to_string`), and neither to a function or a runtime interface with methods (`Map`, `Temporal.Instant`); the pin gives the global `Object`'s members to every object type, so `submilli` mode rejects a call of either member on a receiver upstream does not give it (until then it is accepted, as the base accepted `toString` through `lib.es5`; I-033, D-110) | strict | upstream's "no method `toJson` on `Point`" | PRF-009 | Dropped (D-174, PRF-011: upstream's receivers only; O-112 makes no separate checker rule of the prelude; TypeScript gives `Object`'s members to every object type) |
| no-coercing-apis | `Number(x)`, `BigInt(x)`, `parseFloat`, `isNaN` take only their documented argument types, the prelude's and host's at the pin (D-107) | strict | Test: `crates/submilli-tsc/tests/global_scope.rs` (`coercing_apis_take_their_documented_types`) | INT-002 | Done |
| array-api | as the prelude declares at the pin (O-112, D-107): `reduce` needs an initial value; `flatMap`'s callback returns an array; `Array.from` takes the array-likes the prelude declares and, without a mapper, returns the prelude's `U[]` (`unknown[]`); `Array.isArray` narrows by the prelude's `value is unknown[]`; `filter`, `find`, `findLast` and `every` take the prelude's signatures, with no predicate overload; `flat` is TypeScript's `flat<A, D extends number = 1>(this: A, depth?: D): FlatArray<A, D>[]` (its library's text, `lib.es2019.array.d.ts` at the pin) in place of the prelude's unsound `flat(depth?: number): T[]`, so no row; upstream's bound of the depth to an integer literal of 0 to 20 is reverted (D-174); `Object.assign`, `values` and `entries` keep the prelude's signatures (D-120). The internal file's overloads that typed `Array.from`, `isArray`, `every` and the predicates as upstream's checker does are reverted (D-173, D-174); I-070 asks the prelude for TypeScript's overloads | strict | RT "method `reduce` expects 2 argument(s), got 1". Test: `crates/submilli-tsc/tests/global_scope.rs` (`array_methods_are_the_preludes`, `flat_takes_typescripts_depths`, `flat_unnests_arrays_and_also_union_and_tuple_elements`, `the_preludes_members_are_typed_as_it_declares_them`) | INT-002 | Done |
| array-from-array-like | `Array.from` of an array-like: `const xs: number[] = Array.from({ length: 2 });` checks against the prelude's signature, and the array holds `undefined` at run time (found by the INT-002 review, D-122; formerly I-029) | strict | TypeScript's behavior until the operator decides; the proposal: upstream's rejection of an array-like source whose elements may be missing. Approved by the operator 2026-11-11 (O-124, D-176): the proposal; until it is built, TypeScript's behavior | PRF-009 | Planned |
| string-api | no locale methods but `localeCompare` (which compares code units), no `escape` or HTML methods; `substr` is the prelude's at the pin (D-107) | strict | Test: `crates/submilli-tsc/tests/global_scope.rs` (`string_methods_are_the_preludes`) | INT-002 | Done |
| collections-api | set algebra takes a set only (`ReadonlySet<U>`); `Map` keys statically typed; `Map#forEach`'s callback takes value, key and the map, as the prelude declares at the pin (O-112, D-107); `Set#intersection` returns the prelude's `Set<T>` (the overload narrowing it to `Set<U>`, upstream's `narrow_set_intersection`, is reverted, D-174) | strict | Test: `crates/submilli-tsc/tests/global_scope.rs` (`collections_are_the_preludes`, `the_preludes_members_are_typed_as_it_declares_them`) | INT-002 | Done |
| host-generics | host functions that deserialize need a checkable type argument | strict | RT "`llm.call<unknown>` would not verify anything" | PRF-009 | Planned |
| constructor-as-function | a constructor with a call signature (`String`, `Number`, `BigInt`, `Boolean`, `Error`, and `RegExp`, callable since `1b4bb4bc`, SUB-2140, D-127) is not a function value: `xs.map(String)`, `xs.filter(Boolean)` and `const f: (v: unknown) => string = String` are errors (`spec.md:1587`, "Passing a constructor where a function is expected ... is not supported yet"); the rendered prelude gives such a type a call signature, so the pin accepts them (I-045) | strict | upstream's "expected `(arg0: number, ...) => U`, got `StringConstructor`" | PRF-009 | Dropped (D-174, PRF-011: the spec only; if the back end cannot run one, the lowering that reaches it (INT-014) records a runtime gap with the evidence) |
| method-reference-value | an instance method or a static method is only called: `[1].forEach(console.log)`, `const f = Array.isArray`, `const g = m.get`, `s.toUpperCase` as a value are errors (`spec.md` §2.2, the instance-method rule); a function-typed field is a value (I-045) | strict | upstream's "method `log` must be called — a method reference is not a value" | PRF-009 | Dropped (D-174, PRF-011: the spec only; if the back end cannot run one, the lowering that reaches it (INT-014) records a runtime gap with the evidence) |
| namespace-function-value | a namespace member appears only in call position: `[1, 4].map(Math.sqrt)`, `const t = Temporal.Now.instant` are errors (`spec.md:2179`); an imported function is a value (I-045) | strict | upstream's "namespace function `Math.sqrt` is only valid in call position" | PRF-009 | Dropped (D-174, PRF-011: the spec only; if the back end cannot run one, the lowering that reaches it (INT-014) records a runtime gap with the evidence) |

## 12. Runtime semantics (no compile change)

Listed so help text and generated documentation can state them. Rows marked
`model` in other sections are where the runtime changes typing.

| ID | Behavior | Source |
|---|---|---|
| strings-utf16 | strings are UTF-16 code units; lone surrogates are preserved | RT spec §1.7 |
| absent-vs-undefined | an absent property differs from a present `undefined` (`in`, `Object.keys`, spread, JSON) | RT language.md |
| array-out-of-range | writes out of range (negative, fractional, NaN included) throw `RangeError`; growing `length` throws; there are no sparse arrays. A read of a missing element follows row missing-value (SUB-2148, shipped in `a9892b55`; the pin's lowering throws `RangeError` until INT-010) | RT spec §1.2 |
| structural-equality | `===` on objects, arrays and class instances is deep structural; `Object.is` too (JavaScript's `Object.is` is identity: an upstream defect, row `object-is-identity`; `===` on objects is not lowered yet: INT-006 lowers it as structural, per O-125); `Map`/`Set` keys compare structurally; `Map`/`Set` values themselves by reference | the operator, O-125 (D-198): kept for now, to be revisited (SUB-2261); RT spec §1.6 |
| sorted-keys | `Object.keys/values/entries`, `JSON.stringify` and `main()` output enumerate keys in sorted order (D7), where JavaScript keeps the order a value got its keys in: `JSON.stringify(JSON.parse("{\"b\":1,\"a\":[1,2]}"))` is `{"a":[1,2],"b":1}` (JavaScript `{"b":1,"a":[1,2]}`). An upstream defect (D-190): SUB-2168 (object literals and class instances) and SUB-2125 (records' integer-like keys), upstream note I-090. Test: parity `tests/lowering/108_json_key_order.ts`, which states JavaScript's result and is in the ledger of upstream defects (the run prints the sorted text; INT-014, D-192). The object and class forms get their scripts when INT-006 lowers them | RT spec; INT-014 (D-192), I-090, SUB-2168 |
| json | `JSON.stringify` serializes bigint; `(value, null, space)` is allowed | RT spec |
| math | `Math.round` is computed from `floor(x + 0.5)` (it keeps `-0` for `-0`, `-0.2` and `-0.5`, as JavaScript does; the base's "returns `+0` for `-0`" was wrong, INT-014 review, round 9). Where the sum rounds, the result is not JavaScript's: `Math.round(0.49999999999999994)` is `1` (JavaScript `0`), and an odd integer past 2^52 moves to its even neighbor (`Math.round(4503599627370497)` is `4503599627370498`, `Math.round(-4503599627370497)` is `-4503599627370496`, `Math.round(9007199254740991)` is `9007199254740992`; JavaScript returns each unchanged) (found by the INT-014 review, round 4, through upstream's back end at `88625380`; D-185). An upstream defect (D-190): SUB-2249, upstream note I-083. The functions ECMA-262 calls implementation-approximated (`cbrt`, `expm1`, `log1p`, `tan`, `asin`, `acos`, `atan`, `sinh`, `atanh`, `hypot`) differ from node in the last digit at some values (`Math.cbrt(2.5)` is `1.3572088082974534`, node `1.3572088082974532`): no defect, and no script states such a digit (D-193). Test: parity `tests/lowering/97_math_round_edges.ts`, which states JavaScript's result and is in the ledger of upstream defects (its four checks fail); `86_number_edges.ts` runs the values the back end rounds as JavaScript does | RT; INT-014 (D-185), I-083, SUB-2249 |
| uint8array | owns its storage; `subarray` copies | RT |
| truthiness | full JavaScript truthiness; `&&` and `\|\|` return values | RT llm-prompt |
| template-nullish | templates render `null` and `undefined` as `String(x)` does | RT llm-prompt |
| program-result | `main()`'s return value is the output; top-level statements run before `main` | RT language.md |
| remainder-operator | `%` and `%=` on numbers compute `a - trunc(a / b) * b` (codegen, `crates/interpreter/src/codegen/function_emitter/expr.rs:4106-4129` at `88625380`): JavaScript's remainder for integers below 2^53 and for quotients computed exactly (`5.5 % 2`), but a quotient that rounds to an integer gives `0` (`1 % 0.1`, `10 % 0.2`; JavaScript `0.09999999999999995`, `0.19999999999999946`), a zero result is `+0` (`-1 % 1`, `-4 % 2`, `-0 % 5`; JavaScript `-0`), an infinite divisor gives `NaN` (`5 % Infinity`; JavaScript `5`), and past 2^53 the quotient is inexact (`1e17 % 3` is `0`; JavaScript `1`). An upstream defect (D-173, D-190): the runtime's `%` is not JavaScript's; upstream's SUB-2201 (done after the pin) gives JavaScript's remainder, and the row goes with the re-pin that brings it (I-069). Lowered since INT-015 (D-172), found by INT-004 (D-169). Tests: `crates/submilli-tsc-contract-parity/tests/lowering/103_remainder_edges.ts` and `104_remainder_assignment_edges.ts`, which state JavaScript's results at these edge values and are in the ledger of upstream defects (every check fails, since INT-014, D-191); `41_remainder.ts` and `42_remainder_assignment.ts` run the operands the back end computes as JavaScript does | RT codegen |
| function-to-string | `f.toString()` and `String(f)` of a function give `[object Function]`, where JavaScript gives the function's source text (`Object#toString`, which every value has; found by INT-014 through upstream's back end at `88625380`, D-178). An upstream defect (D-190): SUB-2241, upstream note I-073 (a compiled program holds no source text, so upstream may answer with a documented difference). The same method on an interface value or a constructor at its own type gives JavaScript's text (`[object console]`, `function Number() { [native code] }`); a constructor held at a function type (`const s: () => string = String`) is a function to the back end, and gives `[object Function]` too (INT-014 review, round 5). Test: parity `tests/lowering/89_function_to_string.ts`, which states JavaScript's result and is in the ledger of upstream defects (its three checks fail); `76_object_methods.ts` runs the calls the back end answers as JavaScript does | INT-014 (D-178), I-073, SUB-2241 |
| has-own-host-values | `Object.hasOwn(v, key)` is `false` for a property of a host value (`console`'s `log`), a static member of a constructor (`Number`'s `MAX_VALUE`) and a function's `name`, each an own property in JavaScript (`true`); a string's `length` is found (found by the INT-014 review through upstream's back end at `88625380`, which upstream's own front end reaches too; D-180). An upstream defect (D-190): SUB-2242, upstream note I-074. Test: parity `tests/lowering/90_has_own_host_values.ts`, which states JavaScript's result and is in the ledger of upstream defects (checks 2 to 4 fail) | INT-014 (D-180), I-074, SUB-2242 |
| number-format-ties | `toPrecision` and `toExponential` round an exact tie to even, where JavaScript takes the larger value: `(1.25).toPrecision(2)` is `1.2` (JavaScript `1.3`), `(2.5).toPrecision(1)` is `2` (`3`), `(1.25).toExponential(1)` is `1.2e+0` (`1.3e+0`); `toFixed` rounds as JavaScript does (upstream `crates/interpreter/src/runtime/number.rs` `to_precision_js`, `to_exponential_js` at `88625380`; found by the INT-014 review, round 2; D-181). An upstream defect (D-190): SUB-1741 (item 1), upstream note I-075. Test: parity `tests/lowering/91_number_format_ties.ts`, which states JavaScript's result and is in the ledger of upstream defects (its four checks fail); `78_number_formatting.ts` runs the formatting away from a tie | INT-014 (D-181), I-075, SUB-1741 |
| nan-digits | `NaN` as the digits of `toPrecision` or `toExponential` is read as the omitted argument (the declarations' sentinel): `(1.5).toPrecision(NaN)` is `1.5` (JavaScript throws `RangeError`), `(1.5).toExponential(NaN)` is `1.5e+0` (`2e+0`); `(1.5).toFixed(NaN)` throws `RangeError` (JavaScript `2`) (found by the INT-014 review, round 2; D-181). An upstream defect (D-190): SUB-2243, upstream note I-075. Test: parity `tests/lowering/92_nan_digits.ts`, which states JavaScript's result and is in the ledger of upstream defects (the run throws `RangeError: toFixed digits must be between 0 and 100`) | INT-014 (D-181), I-075, SUB-2243 |
| last-index-of-nan | `lastIndexOf` reads a `NaN` position as `0`, where JavaScript reads it as the end: `"abc".lastIndexOf("c", NaN)` is `-1` (JavaScript `2`) (upstream `runtime/prelude/string/mod.rs` `last_index_of`; found by the INT-014 review, round 2; D-181). An upstream defect (D-190): SUB-2244, upstream note I-076. Test: parity `tests/lowering/93_last_index_of_nan.ts`, which states JavaScript's result and is in the ledger of upstream defects (checks 1 and 2 fail) | INT-014 (D-181), I-076, SUB-2244 |
| static-binding-tdz | a module-level `let` or `const` whose type is an interface of static dispatch (`const out = console`, `let numbers = Number`), read before its declaration has run, is read without a `ReferenceError`, where JavaScript throws one: `function f(): Console { return out; } f().log("x"); const out = console;` prints `x` (upstream's codegen gives a value of such an interface by its type and reads no guarded global, `emit_global_ref` and `emit_static_value`, `codegen/function_emitter/expr.rs` at `88625380`; found by the INT-014 review, round 3). A global of any other type throws (row `nested-function-tdz`, script 69). An upstream defect (D-190): SUB-2246, upstream note I-078. Test: parity `tests/lowering/80_static_binding_early_read.ts`, which states JavaScript's result and is in the ledger of upstream defects (`result 0`, where the script states the `ReferenceError`) | INT-014 (D-183), I-078, SUB-2246 |
| json-parse-range | `JSON.parse` of a number outside the double range throws `RangeError: JSON.parse: number out of range`, where JavaScript reads it as an infinity: `JSON.parse("1e400")` (JavaScript `Infinity`), `"-1e400"` (`-Infinity`), `"[1e999]"` (upstream `crates/interpreter/src/runtime/json_text.rs` at `88625380`; found by the INT-014 review, round 3). An upstream defect (D-190): SUB-2247, upstream note I-079. Test: parity `tests/lowering/81_json_parse_range.ts`, which states JavaScript's result and is in the ledger of upstream defects (the run throws the `RangeError`) | INT-014 (D-183), I-079, SUB-2247 |
| json-stringify-undefined | `JSON.stringify` of a value that has no JSON text stops the program (`cast failure`), where JavaScript gives `undefined` at the type `string` TypeScript gives the call, and the run goes on: a value whose type says so (a function, a constructor, a type parameter bounded by one; the refusal INT-014 wrote for these, row `json-stringify-no-text`, is removed, D-190), and an `unknown` value, a `void` value or a value of a type parameter that holds a function or `undefined` at run time (`JSON.stringify(noop())` of a function that returns nothing). The back end has no `undefined` of the type `string` (`emit_stringify` coerces the result to the call's type, `codegen/function_emitter/json.rs` at `88625380`; found by the INT-014 review, round 3). An upstream defect (D-190): upstream note I-086; upstream's answer after the pin is SUB-2190 (the call typed `string`, a named error where the result would be `undefined`), which is not JavaScript's result either, so the entries are looked at again at the re-pin, with the operator's decision on row `json-stringify-result` (`Proposed`). Tests: parity `tests/lowering/83_json_stringify_undefined.ts` (an `unknown` value that holds a function), `85_json_stringify_void.ts` (`undefined`) and `96_json_stringify_no_text.ts` (a function, a constructor, a bounded type parameter), each of which states JavaScript's result and is in the ledger of upstream defects (the run throws `cast failure`); `82_json_stringify_values.ts` runs the values that have a text | INT-014 (D-183, D-185), I-086, SUB-2190, SUB-2262. The operator's O-126 (D-198) sets the target: the call stays `string` and throws a named error where JavaScript gives `undefined`, so the defect is the internal `cast failure` in place of that error. At the re-pin that brings SUB-2262, the three scripts are restated to expect O-126's error and their ledger entries go |
| number-two-signs | `Number(text)` reads two signs: `Number("++1")` and `Number("--1")` are `1`, `Number("+-1")` and `Number("-+1")` are `-1`, where JavaScript gives `NaN` for each; one sign is read as in JavaScript (found by the INT-014 review, round 4, through upstream's back end at `88625380`; D-185). An upstream defect (D-190): SUB-2250, upstream note I-084. Test: parity `tests/lowering/98_number_two_signs.ts`, which states JavaScript's result and is in the ledger of upstream defects (its four checks fail) | INT-014 (D-185), I-084, SUB-2250 |
| parse-int-precision | `parseInt` of an integer of more digits than a double holds is not the nearest double: `parseInt("123456789012345678901234567890")` is `1.2345678901234566e+29`, where JavaScript gives `1.2345678901234568e+29`, one unit in the last place above; in radix 36 the same text is one unit above JavaScript's (`1.4362876794323633e+45`, JavaScript `1.436287679432363e+45`) (found by the INT-014 review, round 4, and the round-9 sweep; D-185, D-193). An upstream defect (D-190): SUB-2250, upstream note I-084. Test: parity `tests/lowering/99_parse_int_precision.ts`, which states JavaScript's result and is in the ledger of upstream defects (checks 1 to 3 fail) | INT-014 (D-185), I-084, SUB-2250 |
| console-format | `console.log` prints each argument as `String` gives it, joined by a space: no format specifier is substituted (`console.log("%s is %d", "x", 5)` prints `%s is %d x 5`), negative zero prints `0`, an object prints `[object Object]`, an array its elements joined by commas (`1,s,`) and a function `[object Function]`. A JavaScript host substitutes `%s` and `%d` and inspects values (node: `x is 5`, `-0`, `{ a: 1 }`, `[ 1, 's', null ]`, `[Function: inc]`); the console's format is the host's, not ECMAScript's, so upstream may answer with a documented difference (found by the INT-014 review, round 4; D-185). An upstream defect (D-190): SUB-2251 (and SUB-1888 for `-0`), upstream note I-085. Test: parity `tests/lowering/87_console_format.ts`, which states node's output and is in the ledger of upstream defects (the console text above); `43_console_log.ts` runs the forms the back end prints as node does | INT-014 (D-185), I-085, SUB-2251 |
| number-format-edges | `(-0).toExponential()` is `-0e+0` (JavaScript `0e+0`), and `toPrecision` of `NaN` or an infinity with a precision out of range throws `RangeError`, where JavaScript gives the value's name (`(1 / 0).toPrecision(200)` is `Infinity`): upstream checks the range first (`crates/interpreter/src/runtime/number.rs:127-160` at `88625380`; found by the INT-014 review, round 9). An upstream defect (D-190): SUB-2255, upstream note I-093. Test: parity `tests/lowering/109_number_format_edges.ts`, which states JavaScript's result and is in the ledger of upstream defects (checks 1 and 2 fail, then the run throws) | INT-014 (D-193), I-093, SUB-2255 |
| number-radix-digits | `Number#toString(radix)` cuts every fraction at 32 digits and writes digits past a double's precision for a large value: `(0.1).toString(2)` has 32 fraction digits (node 55, the digits that identify the double), `(1e21).toString(36)` is `5v1j4f4ds79m9s` (node `5v1j4f4ds7c000`). ECMA-262 leaves the algorithm for a radix other than 10 to the implementation, so upstream may answer with a documented difference (found by the INT-014 review, round 9). An upstream defect (D-190): SUB-2256, upstream note I-094. Test: parity `tests/lowering/110_number_to_string_radix.ts`, which states node's results and is in the ledger of upstream defects (checks 4 to 6 fail) | INT-014 (D-193), I-094, SUB-2256 |
| repeat-infinity | `"".repeat(Infinity)` is the empty string, where JavaScript throws `RangeError` (the count is checked before the string); a string that is not empty throws (found by INT-014's sweep of the library, round 9). An upstream defect (D-190): SUB-2257, upstream note I-095. Test: parity `tests/lowering/111_repeat_infinity.ts`, which states JavaScript's result and is in the ledger of upstream defects (`result 0`) | INT-014 (D-193), I-095, SUB-2257 |
| locale-compare | `localeCompare` gives the difference of the first code units that differ, where a JavaScript host orders by its collation: `"a".localeCompare("B")` is `31` (node `-1`), `"ä".localeCompare("z")` is `106` (node `-1`); the sign differs from node's for 93 of 364 pairs swept. The collation is the host's, not ECMA-262's, so upstream may answer with a documented difference (row `string-api` names the code-unit order; found by the INT-014 review, round 9). An upstream defect (D-190): SUB-2258, upstream note I-096. Test: parity `tests/lowering/112_locale_compare.ts`, which states node's signs and is in the ledger of upstream defects (checks 4 to 6 fail) | INT-014 (D-193), I-096, SUB-2258 |
| object-is-identity | `Object.is` of two objects or arrays compares their structure: `Object.is(JSON.parse("{\"a\":1}"), JSON.parse("{\"a\":1}"))`, of two parsed `[1,2]` and of two parsed `{}` are `true`, where JavaScript gives `false` (SameValue: two objects are the same value only when they are one object); an object and itself, objects of different content, `NaN`, `-0`, strings, functions, `console` and `Number` agree with JavaScript (found by the INT-014 review, round 11, through upstream's back end at `88625380`, by probing beyond the issue's tests: minor, D-195). An upstream defect (D-190): SUB-2259, upstream note I-101; no operator row approves structural equality for `Object.is`. Test: parity `tests/lowering/114_object_is_identity.ts`, which states JavaScript's result and is in the ledger of upstream defects (checks 2 to 4 fail) | INT-014 (D-196), I-101, SUB-2259 |
| has-own-null | `Object.hasOwn(null, key)` throws `Error: Object.hasOwn called on null or undefined`, where JavaScript throws a `TypeError` (ToObject of `null`); on parsed arrays, strings, numbers and nested objects it agrees with JavaScript (found by the INT-014 review, round 11, through upstream's back end at `88625380`, by probing beyond the issue's tests: minor, D-195). An upstream defect (D-190): SUB-2260, upstream note I-102. Test: parity `tests/lowering/115_has_own_of_null.ts`, which states JavaScript's failure and is in the ledger of upstream defects | INT-014 (D-196), I-102, SUB-2260 |
| to-string-not-callable | `String` of an object whose own `toString` is not a function gives `[object Object]`: `String(JSON.parse("{\"toString\":1}"))`, alone or inside an array, where JavaScript throws `TypeError: Cannot convert object to primitive value` (the conversion skips a `toString` it cannot call, and `valueOf` gives the object, no primitive). No type states the member, so row `to-string-shape` (O-17, a declared member and its warning) does not cover it (found by the INT-014 review, round 11, through upstream's back end at `88625380`, by probing beyond the issue's tests: minor, D-195; recorded in round 12, D-197). An upstream defect (D-190): SUB-1741 (its item 4, a record's `toString` entry that is no function; it existed), upstream note I-104. Test: parity `tests/lowering/116_to_string_not_callable.ts`, which states JavaScript's failure and is in the ledger of upstream defects (the run gives `[object Object]`) | INT-014 (D-197), I-104, SUB-1741 |
| static-property-receiver | a property of an interface of static dispatch (`NumberConstructor`'s `MAX_SAFE_INTEGER`) read from a computed value is read without evaluating the value: with `function nums(): NumberConstructor { calls = calls + 1; return Number; }`, `const m = nums().MAX_SAFE_INTEGER` leaves `calls` at 0 (JavaScript: 1), and a receiver that throws does not throw. Upstream's codegen reads such a property as a constant and emits no receiver (`emit_interface_property`, `crates/interpreter/src/codegen/function_emitter/expr.rs:913` at `88625380`; found by the INT-014 review, round 3). Our tree holds the receiver. Read from a name the back end gives JavaScript's result (script 79). An upstream defect (D-190): SUB-2245, upstream note I-077. Test: parity `tests/lowering/94_static_property_receiver.ts`, which states JavaScript's result and is in the ledger of upstream defects (checks 2 and 4 fail: the calls are not counted) | INT-014 (D-183, D-191), I-077, SUB-2245 |
| generic-main | a script's `main` with type parameters (`function main<T>(): number`) compiles to a module that does not load (`type mismatch: expected (ref $type) but nothing on stack`), where JavaScript runs it: upstream's entry shim calls `main` with no type argument (`__main_output`, `crates/interpreter/src/codegen/mod.rs:1561` at `88625380`), while a generic function takes its type arguments' descriptors; upstream's own front end accepts the program and fails the same way (found by the INT-014 review, round 4). A generic function of any other name runs. An upstream defect (D-190): SUB-2248, upstream note I-082. Test: parity `tests/lowering/95_generic_main.ts`, which states JavaScript's result and is in the ledger of upstream defects (the module does not load) | INT-014 (D-185, D-191), I-082, SUB-2248 |
| static-interface-value | a value of another type in a place whose type is an interface of static dispatch (`Console`, a constructor) is used as the built-in: TypeScript's types are structural, so a script's function is a `BooleanConstructor`, and `const B: BooleanConstructor = never; B(1)` calls `never` in JavaScript and `Boolean` in the back end (`true` for a `never` that returns `false`); the same through a parameter, a result, an assignment, a type argument, a bound and a function type; and `String(B)` fails codegen ("a static binding read as a value has a recorded tag"). Upstream's back end keeps no value of such a type (`emit_static_value`, and the receiver a call drops, `codegen/function_emitter/expr.rs` at `88625380`; found by the INT-014 review, round 5). The built-in itself in such a place runs as in JavaScript (script 88). An upstream defect (D-190): SUB-2252, upstream note I-087. Tests: parity `tests/lowering/100_static_interface_value.ts` (its eight checks fail) and `101_static_interface_value_read.ts` (codegen's failure), each of which states JavaScript's result and is in the ledger of upstream defects | INT-014 (D-187, D-191), I-087, SUB-2252 |
| interface-carriers | a value of static dispatch (`console`, a constructor) or of direct dispatch (a host object such as a file writer) in a place of an interface dispatched through a vtable that it has the members of (a caller's `interface Logger { log(...rest: unknown[]): void }`, `const l: Logger = console`) fails when a member is used: `TypeError: Member is not callable` (`l.log("x")`), or `cast failure` (`const h: HasMax = Number; h.MAX_VALUE`). TypeScript's types are structural, and JavaScript runs each. Upstream reads a member of such an interface from an object of the interface's shape, which those values are not; a script's function or a constructor at a callable interface, and a host object of a vtable interface at a property interface, run (found by the INT-014 review, round 10, through upstream's back end at `88625380`; the reconcile had only loaded such modules). An upstream defect (D-190): SUB-2114, SUB-1832 and SUB-664 (host-backed values at a structural interface; the ledger's case of a host writer names it), all three existing, upstream note I-099. Test: parity `tests/callers.rs` (`a_value_in_a_place_of_a_callers_interface_runs_as_javascript`): eight run tests over a package of interfaces only, each stating JavaScript's result (a function, a constructor and a host object among the three that run), five in the ledger of upstream defects (`callers/…`) | INT-014 (D-194), I-099, SUB-2114 |
| closure-arity | a callable of more than 255 parameters is rejected by upstream's codegen where a closure is made of it: `CompilerFailure::Limit`, "closure signature has 256 parameter slots; the maximum is 255". A script's function of 256 parameters read as a value, a function type of 256 parameters, and, in a caller's declarations, an interface's method, a member's function type, a rest parameter's element and a function type in a callee's parameter types, at every use of the declaration, also one that calls nothing wide. TypeScript bounds no callable's parameters. A script's function of 256 parameters called by its name runs, and a call of a compiled package's function of 256 parameters compiles and loads (found by the INT-014 review, rounds 5, 6 and 8, through upstream's back end at `88625380`). An upstream defect (D-190): SUB-2254, upstream note I-089. Tests: parity `tests/lowering/106_wide_function_value.ts` and `107_wide_function_type.ts`, which state JavaScript's result and are in the ledger of upstream defects (codegen's failure; `105_wide_function.ts` runs), and `tests/limits.rs` (`a_callers_callables_compile_at_the_closure_abis_bound_and_past_it_are_the_back_ends`): nine uses at 256 parameters, each in the ledger (`limits/closure-arity/…`), and each compiled and loaded at 255 | INT-014 (D-191, D-192), I-089, SUB-2254 |
| module-limits | past Wasm's implementation limits upstream's codegen returns a module its engine does not load: a host function of more than 1,000 parameters ("function params size is out of bounds"), and shapes whose generated function passes 7,654,321 bytes (a declared object type of 30,000 fields as a rest parameter's element or an interface's member; 20,000 load). TypeScript accepts the programs; upstream's own front end gives the same module (found by the INT-014 review, round 6, through upstream's back end at `88625380`; D-189). An upstream defect (D-190): SUB-2253, upstream note I-088. Test: parity `tests/limits.rs` (`a_host_function_past_the_engines_parameters_is_the_back_ends`): the host function loads at 1,000 parameters and is in the ledger of upstream defects at 1,001 (`limits/module-limits/a host function's parameters`, the load's failure). The object-type cases have no parity test (the declarations are megabytes and a load takes seconds); no program runs, and none runs wrong | INT-014 (D-189, D-192), I-088, SUB-2253 |
| host-errors | capability denials throw `PermissionDeniedError`, budgets `QuotaExceededError` | RT llm-prompt |

## 13. Submilli rules

Upstream's post-check rules (`typechecker/rules/`) split by kind (D-125,
operator review O-116). **TypeScript rules**, which the pin reports, are this
checker's: submilli mode sets the option that makes each an error, upstream
deletes its copy after the switch, and each difference from upstream's rule is
a row here. **Submilli rules** stay in submilli-runtime and run on the
`TypedAst` this compiler records, which must carry everything they read (doc
comments, the mangled names of `check()` and `registerFinalizer` calls,
`exports`, `unparsed_main`, the named declarations); INT-008 runs them on our
output through the parity crate (upstream's public package entry point:
SUB-2163). A Submilli rule upstream reports during inference is this
checker's, since that inference is replaced; its wording follows upstream's
(D-022), and a rule that differs needs an approved row in
`docs/contract-divergences.md`.

| ID | Rule | Severity | Owner | Status |
|---|---|---|---|---|
| main-required | a script declares exactly one `function main()` with no parameters; a package declares no `main`. The return type may be omitted and is inferred as for any function (D-084, O-06); the runtime encodes the result by that inferred type (spec §1.9), which lowering hands it. The script part is upstream's `main_required`, run on our `TypedAst`; upstream reports a package's `main` during inference, so that part is this checker's (D-125) | error | runtime (scripts); INT-008 (packages) | Planned |
| missing-return | TS2366, and TS7030 under `noImplicitReturns`; upstream's `missing_return`, deleted upstream after the switch (D-125) | error | INT-008 | Planned |
| no-fallthrough | TS7029 as an error (`noFallthroughCasesInSwitch`): a non-empty `case` that falls into the next. That is exactly the form the runtime cannot lower (`TypedSwitchCase` groups consecutive labels into one body, and `emit_switch` breaks after every body), so `fallthrough` is a TypeScript rule that upstream deletes (D-125, D-127). Upstream's rule also rejects a final case without `break`, which tsc and the runtime accept: a recorded relaxation | error | INT-008 | Planned |
| exhaustive-switch | a `switch` without `default` whose cases leave values of its literal, enum or discriminated-union type unmatched: "non-exhaustive `switch`" (upstream's inference, `infer/switch_stmt.rs`, from the narrowed residual; no TypeScript equivalent). This checker's, since upstream's inference is replaced (D-125) | error | INT-008 | Planned |
| unreachable-code | TS7027 is an error (`allowUnreachableCode: false`); upstream deletes `unreachable` (D-125) | error | INT-008 | Planned |
| return-outside-function | a top-level `return` is TS1108, as the pin reports it in both modes; upstream deletes `return_outside_function` (D-125) | error | INT-008 | Planned |
| definite-assignment | TS2564 (`strictPropertyInitialization`, part of `strict`); upstream deletes `definite_assignment` (D-125) | error | INT-008 | Planned |
| super-call | a subclass constructor calls `super(...)` on every path, before any `return` | error | runtime | Not in this compiler (operator, D-125): upstream's `super_call` runs on our `TypedAst`; this checker reports TS2377 and TS17009 |
| capability-consistency | `@capability` doc tags agree with `check()` calls; capability strings are literals | error/warning | runtime | Not in this compiler (operator, O-104): submilli-runtime runs it on the `TypedAst` this compiler produces, which must carry doc comments and resolved `check()` calls |
| security-check-discipline | a value that reaches `submilli:security` `check()` is read once | warning | runtime | Not in this compiler (operator, O-105): submilli-runtime runs it on our `TypedAst` |
| exported-docs | exported declarations and exported interface members have doc comments | warning | runtime | Not in this compiler (operator, D-125): upstream's `exported_docs` runs on our `TypedAst` |
| exported-signature-types | exported signatures use exported types only | error | runtime | Not in this compiler (operator, D-125): upstream's `exported_signature_types` runs on our `TypedAst` and declarations (SUB-2163) |
| doc-consistency | `@param` tags match the parameters, in order; no unknown tags | warning | runtime | Not in this compiler (operator, D-125): upstream's `doc_consistency` runs on our `TypedAst` |
| finalizers | a `finalizer` export has the signature `finalizer(key: string, value: T): void`; `registerFinalizer` is called directly with a value assignable to `T` | error | runtime | Not in this compiler (operator, D-125): upstream's `finalizers` runs on our `TypedAst` and declarations (SUB-2163) |

## 14. Limits

Budgets end in `CompilerFailure::Limit`, never a crash (SAF-001, HRD-002).
Pin limits stay (instantiation depth 100 and count 5M, flow 2,000, relation
depth 100). The lowering keeps only the limits that bound this compiler's
own walks: the typed tree height 1,024 and the type limits (type nodes
65,536, type depth 512), and `COMPILER_STACK_BYTES` 16 MiB; a
`PackageDeclaration`'s own limits (namespace depth 128 among them) are the
contract's, checked on a declaration before it is rendered. The back end's
other limits (class chain 62, closure arity 255, the 32,768 steps of one runtime check and the 50,000 locals of a function,
codegen's `compiler_limits.rs` `MAX_INLINE_VALIDATOR_STEPS` and
`MAX_FUNCTION_LOCALS`) are not the lowering's to apply (D-190, D-197): a
correct tree that meets one is upstream's defect and gets a `runtime` row
(§12: `closure-arity`, `module-limits`); upstream's front end's own
limits are no reference either (D-167, D-171). Since INT-004 (D-158, D-167) the lowering applies
the limits that bound its own walks as they bound the back end's, the
typed height (1,024) and the type limits (nodes, depth), with the back
end's messages, and a budget of its own on the type parts it copies into
the tree, on the nodes it makes that the script did not write (D-160,
D-192) and on its walks of a symbol's list of declarations (a part per
eight declarations, D-196). The back end's own limits are not the lowering's (D-190): a
callable of more than 255 parameters lowers, in a script (INT-004 refused
a script's function and function type of that size; removed by INT-014,
D-192) and in a caller's declarations, and upstream's codegen reports its
closure ABI's limit where it makes a closure of one (the `runtime` row
`closure-arity`, I-089, SUB-2254); past Wasm's implementation limits
upstream's codegen returns a module its engine does not load (the
`runtime` row `module-limits`, I-088, SUB-2253). The
pin's relation depth (100) answers "maybe" past it, which the checker takes
as related; a type deeper than that lowers as the pin checks it (D-165's
refusal was reverted by PRF-011; row `relation-depth`, O-121, is PRF-004's).
Added by this plan: a
parser nesting limit and work budgets for the two cubic inputs found in the
2026-10-24 research (nested array literals, long optional chains).

The scanner and parser bounds (SAF-003, D-070) hold in both modes, since they
bound the stack of the shared parse; no pin corpus case comes near them (at most
104 parser levels and 3 regular-expression levels): `MAX_PARSER_NESTING` 4,096
parser levels, `MAX_REGEXP_NESTING` 256 groups and class sets, and
`MAX_SOURCE_TEXT_BYTES` `i32::MAX` bytes of one text. Past one the program ends in
one `STC0002` (`CompilerFailure::Limit`, located at the token: stage Parse, or Infer
for a JSDoc comment the check reads lazily). Tests: `frontend::parser::limits_tests` and the crash corpus shapes
`deep-*`, `exponent-chain`.

The syntax tree's bounds (SAF-004, D-071) hold in both modes too, and the
corpus does not come near them (at most 17 visitor levels and 696 scan steps;
agent-server 3,890): `MAX_SYNTAX_VISIT_DEPTH` 4,096 levels of one
`NodeVisitor` visit, and `MAX_DYNAMIC_IMPORT_WALK` 2^24 steps of one file's scan
for dynamic imports and `require` calls (I-018's quadratic scan). Past one the
program ends in one `STC0002`, located at the node. Tests: `ast::limits_tests`.

The binder's bound (SAF-005, D-072) holds in both modes, and the corpus does not
come near it (at most 104 levels, `deeplyNestedConditionalTypes.ts`):
`MAX_BIND_DEPTH` 4,096 nested levels of the binder's walk of one file. The binary
frames bind a chain of binary expressions in one level, but a chain in
unreachable code is bound child by child, as Go binds it, so a 4,097-term chain
after a `return` ends in `STC0002` where tsc accepts it; so does a member, call,
element, `!`, tagged-template, qualified-name or `T[]` chain of more than about
4,090 links, and a method-call chain `a.m().m()...` of more than about 2,045
calls (a property access and a call, two levels, each). Past the bound the program ends in one `STC0002`, located at the
node, and the checker does not run. `MAX_BIND_WORK` 2^30 units bounds the
binder's scans that grow faster than their input, which are the pin's (each link
of a chain tested over the rest, each antecedent of a flow label and each
declaration of a symbol compared with the others, the ancestor walks a node runs,
the body of each nested namespace walked again, a diagnostic for each earlier
declaration of a conflicting name), over a program; the corpus needs at most
811,783 units, agent-server 13,861,031, the 10 MB TypeScript compiler fixture
7,007,269. Past it, at about 46,300 operands of a `&&` or `||` chain, assignments
in a `try` block, `case`s of a `switch` or declarations of one name, 11,582
pattern parameters, 463 links of an optional chain `f()?.a?.a...`, 722
conflicting declarations of one name, 418 default exports after as many, about
172,000 conflicts of distinct names (each makes diagnostics, which the allowance
counts for their memory: about 2^19 diagnostic objects in all), 22,370 elements of a pattern 1,000 levels
deep or 15,778 declarations in 1,000 nested namespaces, the program ends in one
`STC0002` (with no location) where tsc accepts it. Tests: `binder::limits_tests`
and the crash corpus shapes `member-chain-200000`, `or-condition-chain-200000`,
`call-chain-200000`, `array-type-chain-200000`, `switch-cases-50000`,
`redeclarations-200000`, `conflicting-declarations-3000`,
`pattern-parameters-100000`, `type-query-names`, `deep-pattern-elements`,
`strict-words-in-deep-blocks`, `nested-namespace-bodies`,
`deep-destructuring-defaults`, `default-export-conflicts`, `default-export-trivia`,
`deferred-expandos`, `namespace-stack-copies`, `private-names-in-a-chain`,
`entity-name-element-arguments`, `conflicts-with-long-names` and
`export-specifiers-in-a-namespace`.

The loader's and the renderer's bounds (SAF-006, D-075) hold in both modes, and the
corpus does not come near them (the floor holds, `results.tsv` byte-identical, with them lowered to 8 levels, 2^20 bytes, 2 nested resolutions, 16 KiB of names (64 names at the per-name charge) and 64 include reason copies): `MAX_MODULE_RESOLUTION_DEPTH` 256
nested package.json targets of one module resolution (conditions, arrays and
`imports` targets that name another `#` specifier); `MAX_NESTED_MODULE_RESOLUTIONS` 32
resolutions that `imports` targets naming other specifiers start within one resolution
(an array of such targets doubles them at each step, so 5 nested arrays reach it; a chain
of 33 ends in `STC0002` where tsc accepts it, and a target that names itself, which tsc
resolves without end until its stack overflows, I-014; D-076);
`MAX_RESOLUTION_NAME_BYTES` 1 MiB of the names and paths that package.json targets
and `paths` or `typesVersions` substitutions map a specifier to within one resolution
(a pattern target puts the subpath at each of its stars, an array of targets makes a
name for each, and each substitution loads the package's directory, which tries every
substitution again, so names grew without bound; each name counts 256 bytes beside
its length for the probes that follow it, and each load of a package's directory the
size of its `typesVersions` table and, when it traces, of the version traces it replays;
D-076, D-077);
`MAX_INCLUDE_REASON_COPIES` 2^16 include reasons that a program copies and explains
for file names that differ only in casing (each casing reports every reason the file is
included; D-077); and
`MAX_LINE_WALK` 2^30 units that the position conversions of a program walk from a
line start: the sum of the columns of the diagnostics, so about 3,600 diagnostics
spread along one 600 KB line, or 33,000 at its start (I-022); and the walk back
from each diagnostic to a comment directive (64 units a line beside its blanks: about
16 million line steps, so 8,000 diagnostics below 512,000 blank lines). Past one the program
ends in one `STC0002` with no location. Tests: the boundary tests
`a_cycle_of_imports_targets_ends_in_the_nested_resolution_bound`,
`a_fan_out_of_imports_targets_ends_in_the_nested_resolution_bound`,
`nested_conditions_meet_the_module_resolution_depth`,
`pattern_targets_meet_the_resolution_name_bytes`,
`a_long_chain_of_imports_loads_on_the_compile_stack`, `the_walk_back_to_a_directive_meets_the_line_walk`,
`types_versions_substitutions_meet_the_resolution_name_bytes`,
`file_name_casings_meet_the_include_reason_copies`,
`a_resolution_counts_its_names_across_ancestors`, `a_types_versions_table_counts_at_each_load`,
`diagnostics_on_a_long_line_meet_the_line_walk`, and the crash corpus shapes
`package-imports-cycle`, `package-imports-chain-400`, `package-imports-fan-out-40`, `package-imports-pattern-fan-out`,
`package-imports-fan-out-deep-directory`, `package-imports-fan-out-types-versions`,
`package-imports-doubling-names`, `package-imports-many-stars`,
`package-exports-array-of-targets`, `diagnostics-below-blank-lines`,
`package-types-versions-fan-out`, `package-names-across-ancestors`, `package-types-versions-large-table`, `file-name-casings-4000`, `file-import-chain-5000` and
`diagnostics-on-a-long-line`.

## 15. Kept on purpose

| ID | Behavior | Why |
|---|---|---|
| tdz | temporal dead zone: a direct early read is a compile error; a captured read before initialization throws `ReferenceError` | the pin and the runtime agree on variables; a nested function used before a `let` or `const` it uses is declared is accepted, as TypeScript accepts it, and throws `ReferenceError` at run time as in JavaScript (the spec's compile error is row `nested-function-tdz`, which the operator rejected, O-119, D-176: `Dropped`) |
| initializer-free-undefined | `let x: T \| undefined;` without an initializer | RT allows it |
| bitwise | bitwise operators and shifts (bigint: all but `>>>`) | RT code and llm-prompt support them; the spec table is stale (D24) |
| destructuring-defaults, import-star, arrow-return-inference, computed-string-keys | as TypeScript | RT code supports them; spec table stale (D24) |
| class-private | `private` is class-scoped as in TypeScript (RT: module-scoped, D21) | stricter is safe |
| tuple-optional, readonly-arrays, string-enums, number-enums, recursive-aliases, type-predicates | as TypeScript | RT executes them |

## Basis of each row (D-173)

PRF-011 checked every row against D-173 (D-174). A row that rejects,
relaxes or retypes holds only on one of the bases below; the rest are
TypeScript's behavior, records of removed code, or `Proposed`.

| Basis | Rows |
|---|---|
| its O-row (the operator review) | every row the operator review names, by its `O-` number, among them `default-import-namespace` (O-74), `prelude-import-noop` (O-110), `ambient-declarations` (O-86), `entry-visibility` (O-93), `type-only-transitive` (O-94), `import-cycles` (O-92), `static-esm` (O-111), `absent-globals`, `curated-prelude`, `array-api`, `string-api`, `collections-api`, `no-reflection-members`, `no-coercing-apis` (O-112), `interface-merging` (O-73), `cast-erased` (O-40), `regex-features` (O-87, O-115) |
| another operator decision | `missing-value` (D-098, revising O-44 and O-45), `test-visibility` (D-017), `missing-return`, `return-outside-function`, `definite-assignment`, `finalizers` and the rest of §13 (D-125, O-116) |
| TypeScript's own behavior (the pin reports it, or accepts it) | `jsdoc-types`, `with`, `mutable-function-binding`, `dynamic-object-index`, `types-scope` (TS6137), `prelude-import` (TS2307: the prelude is the global scope, no module, O-112), `iterable-arity` (TypeScript's arity of `Iterable`), the `keep` rows, §15 |
| `not-lowered` (STC0025, planned) | `not-lowered` |
| resolution by `ModulePath` (O-111; direction-neutral infrastructure) | `module-names` and `module-specifiers` (both retired as gaps: every module name is checked, and a relative specifier names a module by `ModulePath`, so `./b.ts` resolves where the pin reports TS5097 and `./b.js` names nothing where Bundler resolution finds `b.ts`) |
| run-time behavior, no compile change | §12. A row there that names an upstream issue is an upstream defect (D-190): the back end rejects a correct tree or runs it unlike JavaScript, its run test states JavaScript's result and is in the parity crate's ledger (`tests/lowering/upstream-defects.tsv`), and the row goes with the re-pin that brings the fix: `remainder-operator` (SUB-2201), `sorted-keys` (SUB-2168), `function-to-string` (SUB-2241), `has-own-host-values` (SUB-2242), `number-format-ties` (SUB-1741), `nan-digits` (SUB-2243), `last-index-of-nan` (SUB-2244), `static-binding-tdz` (SUB-2246), `json-parse-range` (SUB-2247), `json-stringify-undefined` (SUB-2190), `math` (SUB-2249), `number-two-signs`, `parse-int-precision` (SUB-2250), `console-format` (SUB-2251), `number-format-edges` (SUB-2255), `number-radix-digits` (SUB-2256), `repeat-infinity` (SUB-2257), `locale-compare` (SUB-2258), `object-is-identity` (SUB-2259), `has-own-null` (SUB-2260), `to-string-not-callable` (SUB-1741), `static-property-receiver` (SUB-2245), `generic-main` (SUB-2248), `static-interface-value` (SUB-2252), `interface-carriers` (SUB-2114), `closure-arity` (SUB-2254), `module-limits` (SUB-2253) |
| integration | `package-config` (INT-009) |
| `Proposed` (soundness, the operator's to decide) | `missing-read-storage`. (`json-stringify-result` was rejected by the operator on 2026-11-12 in favour of O-126, D-198.) (The rows PRF-011 wrote as `Proposed` were decided by the operator on 2026-11-11, D-176: `spread-built-in`, `setter-only-read`, `relation-depth`, `tuple-mutators`, `array-from-array-like` and `match-array-elements` approved, O-118 and O-120 to O-124, now on their O-rows' basis; `nested-function-tdz` rejected, O-119, `Dropped`) |
| `Dropped` by D-174 (the spec or upstream's front end only) | `hashbang`, `lexer-whitespace`, `string-escapes`, `object-members`, `constructor-as-function`, `method-reference-value`, `namespace-function-value`, `match-array-write` |
| `Dropped` by D-190 (the back end is no reason to refuse; lowered as TypeScript means, the back end's failure a `runtime` row) | `static-property-receiver`, `json-stringify-no-text`, `generic-main`, `static-interface-value` (INT-014's refusals, removed, D-191), `call-spread-optional-tuple`, `spread-host-backed`, `mapped-built-in`, `class-generic-key`, `generic-defaults` (planned runtime gaps no O-row backs) |

Reverted and removed by PRF-011: `type-only-import`, `namespace-import-members`
and `script-export` (each a rule from the spec with no operator decision).

## Hook table

The profile hooks (`docs/refactor-rules.md` §6): each a named site in the
checker (`crates/submilli-tsc-checker/src/checker/profile.rs`), inert in
`pin` mode (`CompilerOptions::profile`, D-143). PRF-000 places the other
rows.

| Hook | Row | Site | In `submilli` mode |
|---|---|---|---|
| `hook_default_import_namespace` | default-import-namespace | `symbols/aliases.rs` `get_target_of_module_default` (the pin's `can_have_synthetic_default` answer replaced for a package) | an import clause of a package has a synthetic default, the package's namespace; an import or export specifier of `default` of a package has none, so it names an export `default` only (TS2305 without one). A relative specifier keeps the pin's answer for a source module, and has none for a package test's rendered module (D-176, D-179) |
| `hook_prelude_import_noop` | prelude-import-noop | `symbols/aliases.rs` `get_target_of_alias_declaration` (`hook_prelude_import_noop_target`), `declarations/modules.rs` `check_import_declaration` (the named list's resolution) | a forgiven import's names alias the globals of their names, checked as any import's bindings, and its specifier is not resolved |

## Disagreements

Resolutions of the 26 conflicts between submilli-tsc2 (T2) and the runtime
(RT) found in the research (`D1` to `D26` there). Rule: D-007, superseded for the language by D-173; each resolution stands as the operator review decided it.

| # | Topic | Resolution | Rows |
|---|---|---|---|
| D1 | flags or permanent rejection | Cargo features, off by default: `async` (D-010), and `generators`, `overloads`, `symbols` although the spec says Never (D-021); Cargo features by O-48 | §3 |
| D2 | array holes | Reject holes in array literals; keep destructuring holes | array-holes |
| D3 | indexed access | Arrays and tuples read `T` (runtime throws); string-index and `Record` reads are `V \| undefined`. Superseded by D-098: every index read is `T`, as in TypeScript, and a missing value is decided at run time (missing-value) | array-index-type, record-read-undefined, missing-value |
| D4 | `exactOptionalPropertyTypes` | Off, as the runtime (optional properties accept `undefined`). T2's hooks that depend on it are dropped or re-evaluated in PRF-004 | optional-member-width |
| D5 | `==` | Runtime: `==` is `===`. Reject `x == null`; check other `==` as `===` | eq-null, loose-eq-as-strict |
| D6 | object equality | Runtime structural `===`; drop T2's object-equality narrowing rule | §7 |
| D7 | key order | Runtime sorted order; no compile change (upstream plans JavaScript's order: declaration order for object literals and class instances, SUB-2168; integer-like keys first for records, SUB-2125) | sorted-keys |
| D8 | catch and throw | Runtime: `throw` only `Error`, `catch (e)` binds `Error` | throw-error-only, catch-binding-error |
| D9 | reassigning a function | TypeScript and the runtime both reject (TS2630); T2's relaxation dropped | mutable-function-binding |
| D10 | `n++` on a literal type | T2's rejection (sound); the runtime's widening is a checker quirk, reported upstream | update-write-soundness |
| D11 | suppression comments | Inert as the runtime, plus a warning so the author learns it did nothing | suppression-directives |
| D12 | namespaces | Cargo feature `namespaces`, off (spec Phase 2; O-49) | §3 |
| D13 | index keys | String keys only, as the runtime; Cargo feature `record-keys` for the rest (O-46). Superseded by D-082: string, number and template-pattern keys, as the runtime since `aa95aef0`; the feature keeps only unresolved generic keys | number-index |
| D14 | tests and internal exports | The operator's rule (D-017), which upstream adopted after `e983a4f3` | test-visibility |
| D15 | required annotations | The runtime's rule; help prints the inferred type. Superseded by O-06 and D-084: inferred as TypeScript, `main` included | annotations-required |
| D16 | runtime-only restrictions | Adopted as `runtime-gap` rejections | §2 |
| D17 | interfaces with methods | Nominal, as the runtime | nominal-method-interfaces |
| D18 | user predicates | The runtime's static body check | user-predicates |
| D19 | `RuntimeCheckLimitError` | Dropped (the runtime has no such class) | — |
| D20 | persistent cast contracts | Dropped (the runtime checks only at the cast) | checked-as |
| D21 | `private` scope | Class-scoped (TypeScript, stricter than RT) | class-private |
| D22 | iteration protocol | The runtime's named `.iterator()` protocol | named-iterator-protocol |
| D23 | post-check rule list | Add `doc-consistency`; drop T2's unconfirmed "finalizer" | §13 |
| D24 | runtime documents contradict the runtime | The running code wins; file spec fixes upstream | §15 |
| D25 | T1 and T2 inputs | Superseded by D-009 | — |
| D26 | `unknown` as a condition | Reject, as the runtime | unknown-condition |

## Operator review

The operator reviewed the rows one by one on 2026-10-28, each shown with a
code example and whether TypeScript's behavior is sound. These decisions are
the operator's (D-023); an agent does not change them. A row the review
changed says so with its `O-` number.

| # | Row | TypeScript | Decision |
|---|---|---|---|
| O-01 | array-holes | unsound | Reject hole literals; destructuring holes stay legal |
| O-02 | required-initializer | unsound | Reject unless the type includes `undefined`. Revised 2026-11-07 by the operator (D-083): module level only; locals use TypeScript's definite assignment, as the runtime |
| O-03 | definite-assignment-assertion | unsound | Reject |
| O-04 | any-ban | unsound | Ban everywhere (explicit, implicit, contextual, declarations) |
| O-05 | no-evolving-any | sound | Allow evolving types when the type is provable; otherwise `unknown[]` for `[]` and `null` for `null`. Reaffirmed 2026-11-09 by the operator after the `57029ce4` survey: upstream (SUB-2147, "cannot infer the type of `xs` at this read") and tsc's strict mode (TS7034, TS7005) reject a read whose type cannot be determined; this compiler keeps the `unknown[]` fallback, which is sound and accepts more |
| O-06 | annotations-required | sound | Dropped: infer as TypeScript |
| O-07 | void-position | sound | `void` only as a return type |
| O-08 | static-field-init | unsound | Require an initializer; no optional statics |
| O-09 | update-write-soundness | unsound | Reject |
| O-10 | suppression-directives | unsound | Ignore the directive and warn |
| O-11 | eq-null, loose-eq-as-strict | sound (JavaScript semantics) | Reject `== null` and `!= undefined`; other `==` checked as `===` |
| O-12 | plus-no-coercion | sound | Dropped: `+` as TypeScript, objects included |
| O-13 | relational-same-type | sound | Same type only |
| O-14 | unary-numeric | sound | The runtime's rule |
| O-15 | unknown-condition | sound | Dropped: allowed, narrows to `{}` |
| O-16 | homogeneous-arrays | sound | Dropped: infer the union |
| O-17 | to-string-shape | unsound | Allow other signatures, not used for conversion, with a warning |
| O-18 | no-function-type | unsound | Reject |
| O-19 | throw-error-only, catch-binding-error | sound | The runtime's rule: throw `Error` only, `catch (e)` binds `Error` |
| O-20 | array-invariance | unsound | Mutable arrays and containers invariant; `readonly T[]` covariant |
| O-21 | writable-member-invariance | unsound | Writable properties invariant; readonly covariant |
| O-22 | readonly-member-view | unsound | A readonly member does not satisfy a writable one |
| O-23 | method-parameter-variance | unsound | Method parameters contravariant |
| O-24 | callback-return-variance | unsound | Callback results covariant only |
| O-25 | union-member-write | unsound | Reject every write through a union receiver |
| O-26 | empty-object-type | unsound | `{}` not assignable to `object` |
| O-27 | primitive-object-view | unsound (writes) | A primitive does not satisfy a non-empty object type |
| O-28 | branded-primitive-object-view | unsound | Brands are not objects |
| O-29 | primitive-weak-comparability | always-false comparison | Reject |
| O-30 | nominal-classes | unsound (`instanceof`) | Classes nominal |
| O-31 | nominal-enums | unsound | Enums nominal; `number` not assignable to an enum |
| O-32 | nominal-method-interfaces | sound | Interfaces with methods nominal, as the runtime |
| O-33 | optional-member-width | unsound | A source must declare the target's optional members, or be a fresh literal |
| O-34 | generic-limits | sound | Adopt the runtime's limits |
| O-35 | rest-and-overrides | sound | Adopt the runtime's limits |
| O-36 | captured-reassignment | unsound | A variable a closure reassigns never holds a narrowing |
| O-37 | stable-predicate-reference | unsound | No narrowing of elements and other unstable references |
| O-38 | getter-narrowing | unsound | No narrowing of getter reads |
| O-39 | self-referencing-iife, declared-never-calls, closure-assignment-extent | unsound / declaration-order dependent | Keep tsc2's three rules |
| O-40 | checked-as, cast-targets | unsound | Casts checked at run time; untestable targets rejected |
| O-41 | unsound-assertion | unsound | Dropped: `as unknown as T` allowed, the cast is checked |
| O-42 | non-null | unsound | `x!` checked at run time |
| O-43 | user-predicates | unsound | The guard's body must narrow its parameter to the claimed type |
| O-44 | array-index-type | unsound | `arr[i]` is `T`; out of range throws `RangeError`. Revised 2026-11-07 by the operator (D-098): `T` as TypeScript; a missing element is decided where it is checked or read (missing-value) |
| O-45 | record-read-undefined | unsound by default | `rec[k]` is `V \| undefined`. Revised 2026-11-07 by the operator (D-098): `V`, as arrays; a missing key is decided where it is checked or read (missing-value) |
| O-46 | number-index, record-key-normalization | sound | String keys only; the Cargo feature `record-keys` (off by default) accepts number and generic keys. Revised 2026-11-07 by the operator (D-082): number keys allowed, as the runtime; the feature keeps generic keys |
| O-47 | index-variance | unsound | Mutable index signatures invariant |
| O-48 | §3 (all flags) | — | Language flags are Cargo features, off by default; the API keeps upstream's signatures (CD-003 rejected) |
| O-49 | namespaces | sound | Cargo feature `namespaces`, off |
| O-50 | intersections | sound | Intersections of object types allowed and lowered to one object type; others behind the `intersections` feature |
| O-51 | type operators | sound | Allowed wherever sound; lowered to concrete types; a `TypedAst` extension where needed, documented and approved as CD-004 |
| O-52 | prefix-update | sound | Allowed, lowered |
| O-53 | comma | sound | Allowed; extend the `TypedAst` if needed, documented |
| O-54 | call-spread | sound | Allowed; extend the `TypedAst` if needed |
| O-55 | tagged-templates | sound | Cargo feature, off; its `TypedAst` extension documented and gated by the feature |
| O-56 | labels | sound | Cargo feature, off |
| O-57 | for-in | sound | Allowed, lowered to `for-of` over `Object.keys` |
| O-58 | nested-destructuring | sound | Allowed, lowered |
| O-59 | arguments | unsound | Reject |
| O-60 | this-outside-class | unsound | `this` only in class methods and constructors |
| O-61 | computed-methods | sound | Allowed, lowered |
| O-62 | object-literal-accessors | sound | Cargo feature, off |
| O-63 | generic-function-expressions | sound | Cargo feature, off |
| O-64 | construct-signatures, class values | sound | Cargo feature, off |
| O-65 | tuple-rest | sound | Cargo feature, off; `[]` allowed if representable |
| O-66 | enum-forms | sound | `const enum` and constant members allowed; mixed enums and reverse mapping behind a Cargo feature |
| O-67 | satisfies | sound | Allowed, dropped in lowering |
| O-68 | class-forms (placement) | sound | Cargo feature, off |
| O-69 | class-forms (`abstract`, `protected`) | sound | Allowed, lowered; `protected` in `PackageDeclaration` is CD-006 |
| O-70 | class-forms (static accessors, static blocks, `#private`) | sound | Allowed, lowered |
| O-71 | `this` types | sound | Allowed, lowered |
| O-72 | interface `extends` | sound | Allowed, extending the `TypedAst` (CD-005) |
| O-73 | declaration merging | interfaces sound, class + interface unsound | Repeated interfaces merge; class + interface rejected |
| O-74 | default-exports | sound | Reject; `import x from "pkg"` keeps the runtime's namespace meaning. Clarified by the operator 2026-11-11 (D-176): for a package only; `import { default as d } from "pkg"` is TypeScript's TS2305, and a default import of the package's own relative module keeps TypeScript's TS1192 |
| O-75 | export-star | sound | Allowed, expanded at compile time |
| O-76 | var | unsound | Reject |
| O-77 | delete | sound for optional properties, unsound for elements | Allowed on optional properties only; needs a TypedAst node and runtime support (CD-009) |
| O-78 | runtime-evaluation | unsound | Reject |
| O-79 | require, import-equals, export-equals | unsound (`require`) / sound | Reject every CommonJS form |
| O-80 | jsx | sound | Reject; delete the checker's JSX code |
| O-81 | js-input | unsound | Reject; delete JS checking |
| O-82 | decorators | sound | Reject; delete decorator checking |
| O-83 | dynamic-import | sound | Reject |
| O-84 | function-expando | sound | Reject |
| O-85 | prototype-mutation | unsound | Reject |
| O-87 | regex-features | sound | Reject (Rust `regex` engine) |
| O-86 | ambient-declarations | unsound | Two modes: scripts (server) reject `declare`; packages (`submilli build`) accept it as TypeScript, and the runtime adds the `src/config.ts`-only rule on top (supersedes the pending note above) |
| O-88 | using | sound | Cargo feature, off |
| O-89 | template-index | sound | Cargo feature, off. Revised 2026-11-07 by the operator (D-082): allowed, as the runtime |
| O-90 | tuple-index-write | sound | Allowed, with a `TypedAst` and codegen addition (CD-010) |
| O-91 | side-effect-imports | sound | Allowed as TypeScript; modules initialize in import order (CD-011 if needed) |
| O-92 | import-cycles | can read uninitialized bindings | Reject |
| O-93 | entry-visibility | — | Adopt upstream's rule |
| O-94 | type-only-transitive | — | Adopt upstream's rule |
| O-95 | named-iterator-protocol | sound (relaxation) | Adopt the runtime's protocol |
| O-96 | typed-multi-catch | sound (extension) | Adopt the runtime's syntax extension |
| O-97 | product-intrinsics | unsound in TypeScript (`any`) | The runtime's types; passing them as values behind the Cargo feature `intrinsic-values` |
| O-98 | host-generics | unsound in TypeScript | The runtime's rule |
| O-99 | main-required | — | Keep upstream's rule. Revised 2026-11-07 by the operator (D-084): `main`'s return type is inferred when omitted (upstream's rule itself checks only presence, parameters and duplicates) |
| O-100 | no-fallthrough | sound | Keep upstream's rule (error) |
| O-101 | exhaustive-switch | sound | Keep upstream's rule (error) |
| O-102 | unreachable-code | — | Error, as upstream |
| O-103 | super-call | throws at run time | Keep upstream's rule |
| O-104 | capability-consistency | — | Stays in submilli-runtime, run on our `TypedAst`; not part of this compiler |
| O-105 | security-check-discipline | — | Stays in submilli-runtime, run on our `TypedAst`; not part of this compiler |
| O-106 | exported-docs | — | Keep upstream's warnings |
| O-107 | exported-signature-types | — | Keep upstream's rule (error) |
| O-108 | doc-consistency | — | Keep upstream's warnings |
| O-109 | reserved-namespace | sound | Keep upstream's rule: `namespace` is reserved |
| O-110 | prelude-import-noop | — | Keep upstream's behavior |
| O-111 | static-esm | — | Package map only; Node resolution deleted (or kept only in the dev harness, decided in INT-003) |
| O-112 | no-reflection-members, no-coercing-apis, array-api, string-api, collections-api, absent-globals, curated-prelude | — | Follow the runtime's prelude and standard-library declarations; no separate checker rules; hints name the replacements |

| O-114 | typed-json-slot | unsound in TypeScript (`any`) | Allowed, 2026-11-07 (D-085): a direct `JSON.parse` or `response.json()` call written into a typed slot is a checked cast, as the runtime's SUB-1898 |
| O-116 | §13 split | — | The operator, 2026-11-08 (D-125): TypeScript rules are this checker's and upstream deletes them; Submilli rules stay in submilli-runtime and run on our `TypedAst`. Revises O-99 to O-108 where they say where a rule runs |
| O-117 | alignment at `57029ce4` | — | The operator, 2026-11-09 (D-127): TypeScript's semantics wherever sound and executable, not upstream's partial support; an upstream restriction is a row only for a runtime gap or TypeScript's unsoundness |
| O-118 | spread-built-in | unsound in TypeScript | Reject spreading a `Map`, `Set`, `RegExp` or array into an object literal (2026-11-11, D-176) |
| O-119 | nested-function-tdz | — | Keep TypeScript: the run time throws `ReferenceError` as JavaScript does (2026-11-11, D-176) |
| O-120 | setter-only-read | unsound in TypeScript | Reject reading a setter-only property (2026-11-11, D-176) |
| O-121 | relation-depth | unsound in TypeScript | Reject a type nested more than 100 levels (2026-11-11, D-176) |
| O-122 | match-array-elements | unsound in TypeScript | A match array's elements are `string \| undefined` for iteration, spread and the array methods; index reads stay `string` (2026-11-11, D-176) |
| O-123 | tuple-mutators | unsound in TypeScript | Reject `push`, `pop`, `shift`, `unshift` and `splice` on a fixed-length tuple (2026-11-11, D-176) |
| O-124 | array-from-array-like | unsound (the prelude's signature) | Reject `Array.from` of an array-like whose elements may be missing, until the prelude types it as TypeScript does (I-070) (2026-11-11, D-176) |
| O-125 | structural-equality | — (JavaScript compares identity) | Keep `===` on objects, arrays and class instances structural, and `Map`/`Set` keys too, for now; to be revisited (SUB-2261) (2026-11-12, D-198) |
| O-126 | json-stringify-result | unsound in TypeScript (`string` where the run gives `undefined`) | Keep TypeScript's `string` for `JSON.stringify(v)`; where JavaScript gives `undefined`, the run throws a named error (SUB-2262). The `Proposed` retyping to `string \| undefined` is rejected (2026-11-12, D-198) |
| O-115 | regex-features | sound | Cargo feature `regex-features`, off, 2026-11-07 (D-086); on once the runtime's engine supports the constructs (SUB-2078) |
| O-113 | `target`, `lib.*.d.ts` | — | No JavaScript target; the Submilli prelude and `PackageDeclaration`s are the truth (D-025) |

Review complete on 2026-10-28 (O-01 to O-112; O-113 to O-124 added after it). Rows not asked about, and why:
`jsdoc-types`, `with`, `mutable-function-binding` and `dynamic-object-index`
(TypeScript already reports an error); `script-export` (TypeScript accepts it
too, so there is no divergence); `default-import-namespace` (follows O-74);
`async`, `generators`, `overloads` and `symbols` (decided earlier: D-010 and
D-021). The language rows under §12 describe runtime behavior and need no
compiler decision.
