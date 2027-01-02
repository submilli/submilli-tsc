<!--
Adopted 2026-10-28 from a read-only survey of ~/git/submilli-public at e983a4f3.
This describes the contract this compiler implements and produces for the
runtime ("upstream"). Since D-224 (INT-018) the contract is upstream's crate
`submilli-front-end`, which this repository's product crates depend on at
the pin (D-994: its crates.io release); every divergence needs the operator's approval in
docs/contract-divergences.md. Moving the pin to a newer upstream commit is
its own change: re-survey, update this file, the versions and the three
lines of `scripts/fetch-references.sh` that `scripts/check-contract.py`
holds the manifests, the locks and the releases to, and propose a row for
anything that cannot follow upstream.
PIN: 9552962d (2027-01-01, "Release v0.6.10"), INT-617's re-pin (D-2187,
D-2188): the source of `submilli-engine` 0.6.10, and of `submilli-front-end`
0.9.1 (made from 0c493f42, whose contract sources are the pin's). Section 13 lists every contract change from b13b1727 to
aa40a204 and is the description of the API (§13.1); section 14 lists every
change from aa40a204 to 3f7ba121, section 15 every change from 3f7ba121
to 00c48549, section 16 every change from 00c48549 to fe70ef28, section 17
every change from fe70ef28 to 15a099b1, section 18 every change from
15a099b1 to e8c43808, section 19 every change from e8c43808 to d9907470,
section 20 every change from d9907470 to a9c910fb, section 21 every
change from a9c910fb to 465e9495, section 22 every change from
465e9495 to 4df3e80e, section 23 every change from 4df3e80e to 19268bf9,
section 24 every change from 19268bf9 to e319ffe7, section 25 every
change from e319ffe7 to f354577a, section 26 every change from f354577a
to 8f37a4b9, section 27 every change from 8f37a4b9 to d77f62a4, and
section 28 every change from d77f62a4 to the pin. Sections 1 to 7 and
9 were
surveyed at b13b1727 (first at e983a4f3, re-surveyed at ecfff0c7 for
INT-001, moved to 88625380 for INT-012 and to b13b1727 for INT-017, §10 to
§12) and hold at the pin except where §13 and §14 say otherwise; their
citations of the contract's files are at b13b1727 (`git show
b13b1727:<path>`), whose files aa40a204 moved to
`crates/submilli-front-end/src/` (§13). Section 8 is history.
-->
# Submilli compiler/runtime contract (submilli-public, pin 9552962d)

Read-only survey. Repository: `~/git/submilli-public` at the pin `9552962d`
(2027-01-01, "Release v0.6.10"). The original survey (2026-10-28) was at
`e983a4f3`; sections 1 to 9 were re-surveyed at `ecfff0c7` on 2026-11-07
for INT-001, moved to `88625380` on 2026-11-09 for INT-012 (§11.10), to
`b13b1727` on 2026-11-13 for INT-017 (§12.9), their changes to `aa40a204`
are §13 (INT-018), those to `3f7ba121` §14 (INT-029), those to `00c48549`
§15 (INT-041), those to `fe70ef28` §16 (INT-043), those to `15a099b1`
§17 (INT-045), those to `e8c43808` §18 (INT-024), those to `d9907470`
§19 (INT-054), those to `a9c910fb` §20 (INT-070), those to `465e9495`
§21 (INT-091), those to `4df3e80e` §22 (INT-123), those to `19268bf9`
§23 (INT-128), those to `e319ffe7` §24 (INT-150), those to `f354577a` §25 (INT-160), those to
`8f37a4b9` §26 (INT-446), those to `d77f62a4` §27 (INT-545), and those to the
pin §28 (INT-617). Paths below are under `crates/interpreter/src/` unless
they name another crate; sections 1 to 7 cite lines at `b13b1727`.
Signatures are abbreviated (`PD` = `PackageDeclaration`).

Headline facts:

- The "compiler" and the "runtime" are the same Rust crate, `submilli-engine`
  (`crates/interpreter`, Cargo.toml `name = "submilli-engine"`), and since
  the pin the contract between a front end and the engine is a crate of its
  own, `submilli-front-end` (`crates/submilli-front-end`): the `FrontEnd`
  trait and the types it carries (§13). The whole
  pipeline runs in the host process: source -> tokens -> AST -> TypedAst ->
  capture -> desugar -> codegen -> **WebAssembly module bytes** (Wasm GC +
  function references + exceptions). No TypedAst is ever serialized; `TypedAst`
  has no serde derives (`typed_ast.rs:932`).
- What crosses into execution is a Wasm binary (`Vec<u8>`) plus a
  `TypeInfoTable` (serde), and, for packages, a serde-JSON `PackageDeclaration`.
  The host compiles the bytes with `submilli-wasm` (a wasmtime fork, aliased as
  `wasmtime`, `Cargo.toml` workspace deps, version 0.2.0 since d790d249) and runs them.
- A replacement front end therefore has two possible seams: (a) produce the
  in-memory `TypedAst` (+ `Vec<Diagnostic>`, + `PackageDeclaration` for packages)
  that `capture`/`desugar`/`codegen` consume, or (b) produce Wasm directly. Seam
  (a) is what `submilli-tsc2` targeted (INT-002) and is the only realistic one.
- History: between `submilli-tsc2`'s checkout `60f2a857` and `e983a4f3` the
  compiler side did not change (section 8). Between `e983a4f3` and
  `ecfff0c7` it did (section 10), again from `ecfff0c7` to `88625380`
  (section 11), and from `88625380` to the pin (section 12).

---

## 1. Compiler API

### 1.1 Pipeline (`compile.rs`)

Script (`compile_parsed_script`, `compile.rs:716-796`):

1. `parse_script` (`compile.rs:121`): `Asi::new(source, file)` lexer with
   automatic semicolon insertion -> `Vec<Token>` -> `parser::parse_checked`
   -> `lower_patterns` (destructuring lowering, and lifting of block-local
   `interface`/`type`/`enum` declarations to module scope through
   `lower_local_types`, `lower_patterns.rs:30`; "must run before
   type-checking", `compile.rs:157`).
2. `front_end_with_transitive` (`compile.rs:201-250`): merges
   `cached_runtime_package_declarations()` (prelude + host), the stdlib
   declarations, caller packages/MCP packages; calls the `pub(crate)`
   `typechecker::infer::infer_with_transitive_for_owner_checked(owning_package,
   source, "main", &ast, &infer_refs, transitive, test_modules)`
   (`infer/mod.rs:122`), then `rules::check_script(&ta, &infer_refs)`. The
   owner decides whether a dependency's reserved `finalizer` export is
   visible.
3. If any `Severity::Error` -> `Err(diags.into())` (`compile.rs:736`).
4. `capture(ta)` (`typechecker/capture.rs:20`), `desugar(ta, file)`
   (`typechecker/desugar/mod.rs:214`).
5. `codegen::codegen_with_type_info` / `codegen_owned_by` against prelude +
   host + internal + stdlib + external + transitive declarations
   (`compile.rs:752-788`). For a package test file the owner's declaration
   is replaced by one widened with its internal modules' exports.
6. Returns `CompiledScript { wasm, type_info, warnings, timings }`.

Package (`compile_package_sources`, `compile.rs:930-1082`):

1. `infer::check_declaration_types(deps ∪ transitive)` (limits preflight).
2. Each module: `Sources::add(path, text)` -> lex/parse/lower
   (`parse_package_module`, `compile.rs:1169`). The module whose path is
   `config` is parsed instead through `package_config::resolved_tokens`,
   with the install-time overrides substituted (`parse_config_module`,
   `compile.rs:1159`).
3. `infer::infer_package_checked(name, root_module, modules, sources,
   external_packages, transitive_packages)` -> `(TypedAst, PD, diags)`. The
   package rule pass (`rules::check_package`) runs **inside** this function
   (`typechecker/infer/mod.rs:799`), not in `compile.rs`.
4. `TypedAst.internal_modules` is taken; for `PackageSurface::WithTestModules`
   it becomes the `PackageTestSurface`.
5. `compile_capabilities::derive_package_requirements(&decl, &ta, stdlib,
   deps, transitive)` -> `(Vec<DerivedCapability>, warnings)`
   (`compile.rs:1009`).
6. `authority::analyse(&decl, &ta, sources, all decls)` -> `AuthorityMap`
   (`compile.rs:1019`).
7. `capture`, `desugar(ta, root_file)`, `test_exports` for a test build,
   `codegen_package_with_type_info`.
8. Codegen fills `decl.runtime_functions`, `runtime_globals`,
   `closure_caches` (`compile.rs:1067-1069`).
9. Returns `CompiledPackage { wasm, type_info, declaration,
   required_capabilities, authority_map, warnings, test_surface }`
   (`compile.rs:259`).

Every entry runs on a thread with at least
`compiler_limits::COMPILER_STACK_BYTES` of stack (`compile.rs:3-4`).

### 1.2 Public entry points

`compile.rs` (re-exported from `lib.rs`):

| Fn (line) | Signature (abbrev.) |
|---|---|
| `parse_script` (116) | `(source:&str, file:FileId) -> ParsedScript`; methods `external_imports() -> Result<ScriptImports{stdlib, registry_packages, mcp_servers: BTreeSet<String>, tools: bool}, CompileError>` (57; delegates to the next), `external_imports_with_stdlib(&self, stdlib:&[PD]) -> Result<ScriptImports, CompileError>` (63), `has_errors()` (107), `diagnostics()` (111). `ScriptImports` is at 38; `tools` is set when the script imports `@tools` (`runtime::TOOLS_PACKAGE`, `runtime/tools.rs:36`) |
| `typecheck_checked` (301) | `(source, file) -> Result<Vec<Diagnostic> /*warnings*/, CompileError>` (runs capture+desugar too, to enforce limits on the lowered tree) |
| `typecheck_parsed_checked` (315) | `(source, &ParsedScript, stdlib_defs:&[PD]) -> Result<Vec<Diagnostic>, CompileError>` |
| `typecheck_to_typed_ast` (351) | `(source, file) -> (TypedAst, Vec<Diagnostic>)` (conformance only; AST meaningful only if error-free) |
| `typecheck_package_to_typed_ast` (370) | `(package_name, root_module:ModulePath, modules:&[PackageSourceModule]) -> (TypedAst, Vec<Diagnostic>)`: the package counterpart of `typecheck_to_typed_ast` (conformance only). Parses every module past syntax errors and lowers recovered modules (`lower_recovered_module`); infers with stdlib, prelude and host as externals and no transitive set; a module's `FileId` is its index in `modules` |
| `compile_script_checked` (483) | `(source, filename, file, packages:&[&PD], mcps:&[&PD]) -> Result<CompiledScript, CompileError>` |
| `compile_script_owned_by_checked` (499) | `(owning_package, source, filename, file, packages, mcps)`: entry stays `main`, Wasm name section names the package |
| `compile_package_test_checked` (530) | `(owner:&PD, surface:&PackageTestSurface, importer:&ModulePath, source, filename, file, packages:&[&PD]) -> Result<CompiledScript, CompileError>`: a package test file, which may also import the package's non-entry modules by relative path (`../src/paths`); codegen links against the owner's declaration widened with those exports under their mangled names (`test_codegen_owner`) |
| `compile_parsed_script_timed_checked` (643) | `(source, filename, &ParsedScript, stdlib_defs:&[PD], packages, mcps)` |
| `compile_parsed_script_with_transitive_checked` (664) | `(... , transitive:&[&PD])` |
| `compile_package_checked` (793) | `(package_name, root_module:ModulePath, modules:&[PackageSourceModule{path, source}], dependencies:&[&PD]) -> Result<CompiledPackage, CompileError>` |
| `compile_package_with_transitive_checked` (813) | `(... , transitive:&[&PD])` |
| `compile_package_with_transitive_checked_for` (832) | `(stdlib: Stdlib, ...)` (optional `submilli:agents`/`skills`); delegates to `compile_package_configured` with an empty config and `PackageSurface::Public` |
| `compile_package_configured` (854) | `(stdlib: Stdlib, package_name, root_module, modules, dependencies, transitive, config:&BTreeMap<String, String>, surface: PackageSurface) -> Result<CompiledPackage, CompileError>`. Public under `compile::` only, not re-exported at the crate root. `config` holds install-time overrides for the `config` module; without that module it must be empty (`package_config::resolve(&[], config, ..)`) |
| compatibility adapters (1165-1265) | `typecheck`, `compile_script`, `compile_script_owned_by`, `compile_package_test`, `compile_parsed_script_timed`, `compile_parsed_script_with_transitive`, `compile_package`, `compile_package_with_transitive`: same inputs, `Err(Vec<Diagnostic>)` via `CompileError::into_diagnostics`. Of the test entry, only the adapter `compile_package_test` (1195) is re-exported at the root |

Package surface types (`compile.rs`, re-exported in `lib.rs`):

- `PackageSurface::{Public, WithTestModules}` (268). `Public` exports the
  entry module's exports; `WithTestModules` also exports every function,
  global and class static of the non-entry modules, for the package's own
  tests. Such a build must not be published.
- `PackageTestSurface { modules: BTreeMap<ModulePath,
  InternalModuleExports> }` (286): the non-entry modules' exports that
  `compile_package_test_checked` binds a test's relative imports to.

Phase APIs (public):

- `typechecker::infer::infer(source, package_name, &Ast, packages:&[&PD]) ->
  (TypedAst, Vec<Diagnostic>)` (`infer/mod.rs:75`); `infer_with_transitive`
  (82); `infer_with_transitive_checked(...) -> Result<(TypedAst,
  Vec<Diagnostic>), CompileError>` (98). The owner-aware variant
  `infer_with_transitive_for_owner_checked` (120) is `pub(crate)`.
- `infer_package` (355) / `infer_package_checked(name, root:ModulePath,
  modules: Vec<(ModulePath, FileId, &Ast)>, &Sources, external:
  BTreeMap<String, PD>, transitive: BTreeMap<String, PD>) -> Result<(TypedAst,
  PD, Vec<Diagnostic>), CompileError>` (380).
- `typechecker::rules::check(&TypedAst)` (`rules/mod.rs:31`),
  `check_script(&TypedAst, deps:&[&PD]) -> Result<Vec<Diagnostic>,
  CompileError>` (40), `capability_binding_type(pkg, deps, ty, path) ->
  Option<Type>` (81, used by `submilli-build/src/capabilities.rs`). Since
  7fb0831e (SUB-2163) the package rules are public too, over a supplied
  `TypedAst`: `check_package(&TypedAst, &PD, deps) -> Result<Vec<Diagnostic>,
  CompileError>` (97), and `check_script_submilli` (58) and
  `check_package_submilli` (112), which run only the rules specific to
  Submilli (`run_rules`' `include_typescript: false`), for a tree typed by
  either front end. They read the root module from
  `TypedAst.package_root_module` (§2.1).
- `capture(TypedAst) -> Result<TypedAst, CompilerFailure>`
  (`capture.rs:20`); `desugar(TypedAst, FileId) -> Result<TypedAst,
  CompilerFailure>` (`desugar/mod.rs:214`).
- `codegen::codegen(source, filename, file, &TypedAst, deps:&[&PD]) ->
  Result<Vec<u8>, CompilerFailure>` (`codegen/mod.rs:760`); `codegen_owned_by`
  (720); `codegen_with_type_info` (748); `codegen_package_with_type_info(&Sources,
  file, &TypedAst, deps)` (766); all but the first return `GeneratedModule {
  wasm, type_info: TypeInfoTable, runtime_functions, runtime_globals,
  closure_caches }` (740).
- `compile_capabilities::derive_package_requirements` (`compile_capabilities.rs:42`,
  a `pub mod` since 7fb0831e) and `authority::analyse` (`authority.rs:178`)
  are public.
- Declaration providers: `runtime::stdlib_package_declarations()`
  (`runtime/host.rs:2041` -> `stdlib/mod.rs:215`, core list at 201-217:
  code, crypto, embedding, fs, git, http, llm, secrets, security, session, url,
  uuid, variables, alphabetical, "codegen import-emission relies on this
  order"); `runtime::prelude::cached_runtime_package_declarations() -> (&[PD]
  prelude, &[PD] host, &[PD] internal)` (`runtime/prelude/declaration.rs:222`):
  prelude = one merged `submilli:prelude`; host = `submilli:number`,
  `submilli:temporal` (`runtime/host.rs:2024`); internal
  (`runtime/host.rs:2032`) = `submilli:json`, `submilli:mcp`,
  `submilli:tools` (`runtime/tools.rs:216`) and a second declaration named
  `submilli:number` holding `toNumber(string)` (`number_coercion_definitions`,
  `host.rs:2072`);
  `Stdlib::core()` / `OptionalPackage::{Agents, Skills}` (`stdlib/mod.rs:56`);
  `submilli:test` (`stdlib/test.rs`).

Execution APIs (`runtime/`): `RuntimeConfig::engine()/wasmtime_config()`
(`runtime/mod.rs:573,584`), `store_async` (631), `install_runtime_store_bound`,
`install_package_modules_async(linker, store, &[LinkedPackageModule{module,
declaration, type_info}])` (`runtime/mod.rs:422`; `LinkedPackageModule` at
306), `instantiate_program_async(linker, store, &Module)`
(`runtime/exec.rs:21`), `dispatch_main_async(store, &Instance) ->
Result<Option<String>>` (`exec.rs:35`; calls export `main`, then
`__main_output` to stringify), `StoreData::install_type_info(TypeInfoTable)`
(`runtime/mod.rs:392`), one-shot `RuntimeConfig::run / run_compiled` (660,
671), and `invoke_finalizer_async(store, packages, FinalizerCall{package, key,
value}) -> Result<(), FinalizerError>` (`runtime/finalizers.rs:81`), which
restores a stored finalizer argument through the package's
`pkg#finalizer:argument` export.

### 1.3 Outputs and errors

- `CompiledScript { wasm: Vec<u8>, type_info: TypeInfoTable, warnings:
  Vec<Diagnostic>, timings: PhaseTimings{lex, parse, typecheck, capture,
  desugar, codegen} }` (`compile.rs:296`).
- `CompiledPackage { wasm, type_info, declaration: PD, required_capabilities:
  Vec<DerivedCapability>, authority_map: AuthorityMap, warnings, test_surface:
  Option<PackageTestSurface> }` (`compile.rs:259`). `test_surface` is `Some`
  only for `PackageSurface::WithTestModules`.
- `CompileError { diagnostics: Vec<Diagnostic>, fatal: Option<CompilerFailure>
  }`; `CompilerFailure::{Limit{stage, span:Option<Span>, message, help},
  Internal{stage, span, message}}`; `CompilerStage::{Parse, Infer, Codegen}`
  (`compiler_error.rs`). `into_diagnostics` appends the fatal as an error
  diagnostic at `span` or `Span::at(FileId::COMPILER)`; Internal gets help
  "report this compiler error with the source program". Entry points cut a
  Limit span to its first line (`with_limit_span_cut`).
- Warnings are returned only on success (`warnings_only`, `compile.rs:1203`);
  any `Severity::Error` aborts before capture/codegen.

### 1.4 Who calls what (production paths)

| Caller | Call |
|---|---|
| CLI `submilli check` | `crates/submilli/src/commands/check.rs:25` `typecheck(&source, file)`; renders with `diagnostics::render_collection` (:38) |
| CLI `submilli run` | `crates/submilli/src/commands/run.rs:380` `parse_script`; :381 `stdlib_package_declarations()` (:463 drops `submilli:git` unless the blueprint enables git); :464 `compile::compile_parsed_script_with_transitive`; :490/821-835 `Module::new` per package artifact wasm (:828); :589 `Module::new(compiled.wasm)`; :609-610 `instantiate_program_async` + `dispatch_main_async` |
| CLI `submilli build` (package tests) | `crates/submilli/src/commands/build.rs:1073` `compile_package_test` for `tests/*.test.ts`; :886/:893/:1105 `Module::new`; :1128-1129 instantiate/dispatch |
| Package build driver | `crates/submilli-build/src/driver.rs:229` `compile_package_configured(Stdlib::core(), name, ModulePath::from("lib"), modules, deps, transitive, overrides, surface)` with `PackageSurface::Public` (:84, :167) or `WithTestModules` (:104) (decl caches at :184-191); writes artifacts |
| Doc-example check | `crates/submilli-build/src/doc_examples.rs:66` `compile_script` |
| Capability schema | `crates/submilli-build/src/capabilities.rs` uses `capability_binding_type` (:241), `DocComment`, `PD` |
| Server execute | `crates/submilli-server/src/runner.rs:81` `parse_script`; :64 `external_imports()`; :310-318 `compile_parsed_script_timed` inside `compiler_thread::run` (`compiler_thread.rs:26`, thread of `COMPILER_STACK_BYTES`, panics caught as `CompilerThreadError::Panicked`); :365 `data.install_type_info` before store creation; :387 `Module::new(engine, &compiled.wasm)`; :427 `instantiate_program_async`; :436 `dispatch_main_async` |
| Server package prep | `crates/submilli-server/src/app.rs:1269` `Module::new` per artifact; `PreparedBlueprintPackages{import_suggestions, stdlib_declarations, script_declarations, modules}` (:1288); `selected_stdlib_declarations` (:1620) |
| MCP and tool virtual packages | `crates/submilli-shared/src/mcp/catalog.rs` maps `tools/list` to a `PD` with `virtual_dispatch = Some(VirtualDispatch::Mcp{server})` (:88, from `build_mcp_definitions` :64); application tools get `VirtualDispatch::Tools` (`build_tools_definitions`, :76); `discovery.rs:190` `defs_refs()` "as the slice `compile_script` wants" |
| Conformance | `crates/conformance/tests/support/case_errors.rs:141` `typecheck_to_typed_ast`; :181 `typecheck_package_to_typed_ast` |
| `submilli-blueprint` | does not depend on the engine |

Discovery/LLM tools (CLI and server) also use `packages::{docs, search,
builtins, builtin_lookup, render_declarations, render_declarations_for,
suggest_filtered, unknown_member_message, package_correcting_message,
builtin_no_import_note, bare_name_note, ambiguous_bare_name_message,
catalog_filtered}` (`packages.rs:52-1159`).

### 1.5 Host versus Wasm, and the artifact

- Compilation (lex through codegen) is native Rust in the host process: server
  worker on a dedicated compiler thread; CLI on its own thread.
- Codegen emits a Wasm module with `wasm-encoder` 0.248 (`codegen/mod.rs:54`).
  The module exports `main` and `__main_output` (`codegen/mod.rs:1932-1935`),
  imports functions and globals from modules named by each
  `PackageDeclaration::package_name` (`submilli:prelude`, `submilli:fs`,
  `@org/pkg`, ...) plus internal host modules (`__submilli_internal`,
  `runtime/host.rs:25`). It carries DWARF custom sections for backtraces
  (`codegen/mod.rs:2208-2222`), a `name` section naming the owning package,
  "the sole source of caller identity for capability checks"
  (`codegen/mod.rs:2224-2231`), and passive data segments for UTF-16 string
  and bigint pools.
- The engine (`runtime/mod.rs:584-622`): Cranelift, `OptLevel::None`, fuel,
  epoch interruption, `wasm_gc`, `wasm_function_references`,
  `wasm_exceptions`, GC heap charged to the tenant limiter.
- Per-request scripts: `CompiledScript.wasm` goes to `Module::new` immediately
  (never cached); `type_info` goes to `StoreData::install_type_info`.
- Packages: artifact directory (`crates/submilli-build/src/artifact.rs:44-52`,
  `ARTIFACT_SCHEMA_VERSION = 19`, bumped on every runtime release):
  `pkg.wasm`, `package-declaration.json` (serde JSON of `PD`),
  `type-info.json` (`TypeInfoTable`), `capabilities.yaml`, `metadata.json`
  (`ArtifactMetadata`, which carries the install-time `config:
  PackageConfig`, `artifact.rs:150`), `docs/readme.md`, `sources.json`.
  Read limits: 256 MiB per file, 512 MiB total, 4,096 packages. Consumers
  load the declaration for typing/linking and the wasm for
  `install_package_modules_async`.
- `TypeInfoTable { package_name, types: Vec<TypeInfo{id, kind}> }` with
  `TypeInfoKind::{Null, Undefined, Boolean, Number, String, NumberLiteral,
  StringLiteral, BooleanLiteral, Array, Tuple, Object{fields}, Union,
  Unsupported{label}}` (`type_info.rs`). It is collected from
  `TypedAst.shapes` and is used at run time to render values.

---

## 2. TypedAst

Files: `typed_ast.rs` (2,009 lines), `types.rs` (2,847), `shape.rs` (263),
`typechecker/infer/narrowing.rs` (2,547), `ast.rs` (1,202; `ExprId(u32)`,
`StmtId(u32)`, `Ident{name, span}`, `BinOp`, `UnOp`, `PostfixOp`,
`BindingKind`), `arena.rs` (304), and the identities of the utility types in
`typechecker/infer/utility_types.rs` (1,473; `utility`, `deferred_application`,
which `Type::is_utility_application` and `is_type_operator` call).

### 2.1 Container (`typed_ast.rs:932-1074`)

`TypedAst` (Default, Clone, Debug; **not** serde). Private arenas `exprs:
Vec<TypedExpr>`, `stmts: Vec<TypedStmt>`, accessed by `try_push_expr/stmt`,
`try_expr/stmt(_mut)` returning `ArenaError` (max `u32::MAX` nodes). Public
fields:

- Program: `package_name` (default `"main"`), `globals: Vec<TypedGlobal{name,
  mangled_name, ty, kind: Let|Const, doc, span}>`, `functions:
  Vec<TypedFunction{name, mangled_name, generics: GenericParameters, params:
  Vec<TypedParam>, return_type, type_predicate, body: StmtId, doc, span}>`
  (`GenericParameters` is `PackageDeclaration`'s, §3.1, as are the generics
  of `TypedClassMethod`, `TypedInterfaceDecl`, `TypedInterfaceMember::Method`
  and `TypedTypeAliasDecl`),
  `top_level_statements` (the `_start` body; global initializers as
  `AssignGlobal`), `types: Vec<TypedTypeDecl::{Interface, Class, NumberEnum,
  StringEnum, Alias}>`, `shapes: Vec<Shape>`, `exports: Vec<ExportEntry{
  public_name, target, kind: Function|Global|Type, span}>`,
  `imported_packages: BTreeSet<String>`, `class_declaration_points`,
  `rebindable_globals` (a script's or package's own module `let`s and
  static fields not `readonly`, and since INT-008, D-765, another
  package's `let` and a
  dependency class's static field not `readonly` that the tree reads or
  writes), `unparsed_main: bool` (mirrors `Ast::unparsed_main`, a `main`
  that did not parse).
- Package fields: `internal_modules: BTreeMap<ModulePath,
  InternalModuleExports{values, types, unexported}>` (non-entry modules'
  exports; filled by package inference and taken by
  `compile_package_sources` before capture, `compile.rs:1003`),
  `package_root_module: Option<ModulePath>` (`typed_ast.rs:1046`, 7fb0831e:
  the root module of a package, `None` for a script; the public package
  rules report module diagnostics in path order with it),
  `test_exports: Vec<ExportEntry>` (extra Wasm exports of a
  `WithTestModules` build), `finalizer_argument:
  Option<FinalizerArgumentCheck{target, check}>` (the check codegen emits in
  the hidden export that restores the finalizer argument;
  `typed_ast.rs:1079-1119`), `function_invoke: Option<FunctionInvokePlan{
  arguments: Vec<FunctionArgumentCheck::{Checked(..), Uncastable{reason}}>,
  return_type}>` (`:1065`, 7355f424: a `@functions/<name>` module's `run`,
  its arguments checked and its result encoded as JSON for the host;
  `None` elsewhere).
- Missing reads (SUB-2148, a9892b55; ordered since 73fe802c), at the head
  of the struct with the spread tables below: `maybe_missing_locals: BTreeMap<Span, MaybeMissingLocal{message,
  has_present_flag}>` (function-local `let`/`const` declarations, by name
  span, and assignment temporaries, that hold a read which may have found no
  value: stored as `T | undefined`, a use left at `T` throws
  `MissingValueError` with `message`), `widened_missing_reads:
  BTreeMap<ExprId, Type>` (each such read that reaches a check or a place
  holding `undefined`, with its written type), `missing_reads_undefined:
  BTreeSet<ExprId>` (generic `o[k]` reads typed `T[K]` whose missing key
  reads `undefined`, 57029ce4) and `widened_bindings: BTreeSet<Span>`
  (declarations and assignment targets whose recorded type is the `T |
  undefined` storage). Methods `written_type(id)` and
  `written_binding_type(span, ty)` give the types as written.
- Spread arguments (SUB-2138, 6deaa4a9): `call_spread_index_reads`,
  `call_spread_values` (operands written as `...x` to a rest parameter) and
  `tuple_call_spread_sources` (tuples expanded into positional arguments,
  evaluated once), each a `BTreeSet<ExprId>`; inference builds a synthetic
  `ArrayLiteral` and `IndexAccess` reads of it.
- Side tables: `parameter_default_prologues`, `closure_this`,
  `closure_names`, `nested_function_names`, `placeholder_closures`,
  `authored_arguments` (keyed by call span `(file, start, end)`, each a
  `Vec<TypedArrayElement>` since c303ebed: a written argument is `Value`, a
  spread one `Spread`),
  `authored_parameter_types`, `postfix_operand_types` (the narrowed type a
  binding's postfix `++`/`--` reads, keyed by the name's span),
  `parameter_inputs`, `parameter_initializations`, `runtime_source_types`,
  `runtime_chain_types`, `spread_mask_fields`, `spread_omitted_fields`,
  `inherited_static_receivers: BTreeMap<ExprId, MangledName>` (static
  member reads or calls named through a subclass that inherits them, such
  as `Sub.hello()`, with that subclass), `exhaustive_switches`,
  `runtime_type_tests: BTreeMap<Type, FieldNarrowingTest>`,
  `runtime_class_fields`, `runtime_class_contexts`,
  `runtime_field_guards` (`runtime_class_parameters` is gone since
  c303ebed).
- `TypedParam { name, optional, ty, boxed, rest, default:
  Option<DefaultValue> }`.
- `TypedClassDecl { name, generics: GenericParameters, fields:
  Vec<TypedClassField{..., method_signature, narrowing_check}>,
  static_methods, static_fields, constructor, inherited_ctor_params,
  methods, accessors: Vec<Getter|Setter>, extends: Option<ClassExtends{parent,
  args}>, implements, mangled_name, doc }` (the generics and the parent's
  type arguments since c303ebed); field guards `FieldNarrowingCheck { declaration, test:
  FieldNarrowingTest::{NonNull, Shape(Type), Interface(..), Substituted,
  Representation}, minimal_test_target, message }` (serde, also stored in
  `PD`); an interface's test `InterfaceNarrowingTest { index, more_indexes,
  members, methods, non_shape_carriers, shape_allowed, nullable, undefined }`
  (`:1349`; `more_indexes` the signatures beside `index`, CD-013);
  `TypedInterfaceDecl { property_names, index, more_indexes, name, generics,
  extends: Vec<Type>, members, doc }` (`:1505`; `extends` the bases its
  `extends` clause names, CD-005, `members` the declaration's own);
  `InterfaceCarrier` enumerates host carriers (Number, ..., `FunctionAny`
  and `Function(T)` since c303ebed, RegExp,
  RegExpMatch, RegExpMatchArray, Temporal*, Fs*, HttpResponse, SessionEntry,
  ...; `typed_ast.rs:1372`). `TypedClassField.method_signature` marks a
  bodyless optional method `f?(): T;`, which emits nothing
  (`typed_ast.rs:1276`).

### 2.2 Expressions: `TypedExprKind` (43 variants, `typed_ast.rs:15-271`)

`TypedExpr { kind, span, ty: Type }`.

- Literals and leaves: `Number(f64)`, `BigInt(String)`, `String(String)`,
  `Boolean`, `Null`, `Undefined`, `This`, `Regex{source, flags}`.
- References: `LocalRef{ident, boxed}`, `LocalNarrowRef{binding, path:
  ReferencePath}`, `GlobalRef{mangled, name}`, `FunctionRef{mangled, name}`
  (closure adapter), `NumberEnumMember{enum_mangled, variant, value: f64}`,
  `StringEnumMember{.., value: String}`.
- Sequencing: `EffectThen{effect, result}` (`void`), `Sequence{stmts,
  result}` (assignment as a value).
- Operators: `Binary{op, lhs, rhs}` (`BinOp`: arithmetic, `**`, bitwise,
  shifts, `===`-only equality, comparisons, `And`, `Or`, `In`,
  `NullishCoalesce`), `Unary{op: Not|BitNot|Neg|Pos}`, `Ternary`,
  `NullishCoalesce`, `PostfixUnary{op, target: PostfixTarget::{Local, Global,
  Field, Index}}` (expression position only), `NonNullAssert` (runtime
  checked), `TypeofTag{value, tag: Undefined|BigInt|Number|String|Boolean|
  Object|Function}`, `InstanceOf{value, class: ClassRef}` (or `class:
  Uint8Array`, the byte array's `ref.test`, upstream's own codegen arm,
  `codegen/function_emitter/expr.rs`; this compiler writes it for `x
  instanceof Uint8Array` since INT-120, D-666).
- Dispatch kinds:
  - `Call{mangled, args, type_predicate}`: direct `call`. `new C(...)`
    lowers to `Call` of `<C>#constructor` (`infer/expr.rs:4038-4232`).
  - `CallClosure{callee, args}`: `call_ref` through a value.
  - `VirtualCall{target: VirtualDispatch, tool: String, args}`
    (`typed_ast.rs:96-100`): `@mcp/<server>` and `@tools` calls, through the
    package's single host fn (`submilli:mcp.call` or `submilli:tools.call`).
    The typechecker wraps a known-return call in an ordinary `Cast`. This
    compiler writes it since INT-008 (D-764), and a function of such a
    package read as a value as upstream's adapter function
    (`tool:value:<mangled>`, named `<package>.<tool>`; since INT-137 the
    mangled name is a segment past `tool:value:`, so no exported name,
    one segment of any text, is it, D-998).
  - `GenericCall{mangled, type_args, args: Vec<GenericArgument{expr,
    is_generic}>, return_cast, type_predicate}`. Since 57029ce4 `is_generic`
    is `Type::lowers_to_erased_slot` of the parameter (was a bare `TypeVar`)
    and `return_cast` is set by `return_erases_to_object_slot`
    (`generic.rs:373`); `GenericMethodCall` alike.
  - `IntrinsicCall{kind: Intrinsic::{Assert, JsonStringify, JsonParse,
    BigIntFromString, ToString, ToObject}, args}`. `ToObject` (`typed_ast.rs:584`)
    marks a `{}` value flowing into an object type.
  - `MethodCall{receiver, iface: MangledName, name, args, type_predicate}`:
    codegen composes `<iface>#<name>` (direct thunk, else vtable).
  - `GenericMethodCall{receiver, iface, name, type_args: Vec<Type>, args:
    Vec<GenericArgument>, return_cast, type_predicate}`. `type_args` holds the
    method's own type arguments for a runtime-generic host method
    (`Response#json<T>`), passed in a trailing `$types` environment; it is
    empty for every other method.
  - `SuperCtorCall{parent, args}`, `SuperMethodCall{owner, name, args}`.
- Construction and access: `ObjectLiteral{members: Vec<TypedObjectMember::
  {Computed, Value, Spread{source, by_name}}> (source order), fields:
  Vec<TypedObjectFieldOrigin{name, source: Literal|Absent|Spread{..,
  fallback}, optional, ty}> (canonical layout)}`, `ArrayLiteral{elements:
  Value|Spread, element_ty}`, `TupleLiteral{elements, element_types}`,
  `FieldAccess{receiver, name}`, `InterfacePropertyAccess{receiver, iface,
  name}`, `IndexAccess` (legal on an erased generic receiver since
  57029ce4), `OptionalChain{base, parts: Vec<TypedChainPart::{Constraint,
  Field, InterfaceProperty, Index, Call{.., union_signature}, MethodCall{iface,
  ..}, NonNull}>}` (each part has `result_ty`; all but `Constraint` and
  `NonNull` have `optional`). `Constraint{result_ty, span}` (8e1bf74f,
  SUB-2145) is a view through a proven generic constraint which, unlike
  `NonNull`, keeps nullish values for a following `?.`.
- Functions: `Closure{runtime_generics, params, return_type, body:
  Expr|Block, captured: Vec<CapturedVar{name, ty, boxed}>}` (`captured` is
  empty until `capture`).
- Narrowing and casts: `Narrowed{path, source, binding, cast_info, inner}`
  (dependent side of `&&`/`||`/ternary), `Cast{value, target_ty, check:
  Option<Box<Type>>}` (`check` = structural runtime test; `None` = proven
  upcast).

### 2.3 Statements: `TypedStmtKind` (21 variants, `typed_ast.rs:659-792`)

`Let{name, ty, value, boxed, doc}` (function-local; top-level lets are
globals), `ReboxLocal`, `Const`, `If`, `While`, `For{init: Vec<StmtId>,
condition, update, body}` (pre-desugar; one `init` statement per declarator,
`typed_ast.rs:701`),
`ForOf{binding_kind, name, element_ty, iter, body, kind: ForOfKind::{Array,
Iterator, Iterable}}` (pre-desugar), `DoWhile` (pre-desugar), `Switch{
discriminant, discriminant_ty, cases: Vec<TypedSwitchCase{values:
Vec<TypedSwitchValue::{Expr{label, comparison, literal}, String, Number,
Boolean, Null, Undefined, Enum}>, body, span}>, default}`, `Break`,
`Continue` (no labels), `Return(Option)`, `Throw{value}` (value must be an
`Error`), `Try{body, catches: Vec<TypedCatchClause{binding, ty: ClassRef,
body, boxed, span}>, finally}` (multiple typed catch clauses dispatch on the
nominal class), `Expr`, `Block`, `AssignLocal{ident, target_ty, value, boxed,
narrowed_shadow_ty}`, `AssignGlobal{ident, mangled, target_ty, value}`,
`AssignField`, `AssignIndex{.., elem_ty}`, `NarrowRegion{path, source,
binding, cast_info, body}`.

### 2.4 `Type` (`types.rs:394-599`, 37 variants; Clone, Ord, Hash, serde)

`Number`, `NumberLiteral(LiteralF64)`, `BigInt`, `BigIntLiteral(String)`,
`String`, `StringLiteral`, `TemplateLiteral{parts: Vec<String>,
substitutions: Vec<Type>}`, `Uint8Array`, `Boolean`, `BooleanLiteral`,
`Null`, `Undefined`, `Void`, `Unknown` (absorbs unions), `Function{params,
optional: usize, ret, predicate, has_rest}`, `Object{fields:
BTreeMap<String, ObjectField{ty, optional, readonly, method}>, index:
Option<IndexSignature>, more_indexes: Vec<IndexSignature>}` (`more_indexes`
since b13b1727, CD-013: `index` is the `string` signature, else the first in
`IndexSignature` order, `more_indexes` the others in that order; built by
`split_index_signatures`, walked by `stored_index_signatures`, both
re-exported at the root), `Array`, `Tuple(TupleType{elements, optional})`,
`Readonly(Array|Tuple)`, `Error` (already reported), `Never`,
`TypeVar(String)` (signature form), `GenericParam{id, name}` (body form),
`Refined{original, ty}` (also `T & {}` narrowing), `InterfaceRef{mangled,
package, name, args}`, `ClassRef{..}`, `NumberEnum{.., member}`,
`StringEnum{.., member}`, `Union(Vec)` (canonical: sorted, deduplicated,
flat, no `Error`, at least 2 members; build only via `Type::union`),
`Alias{mangled, package, name, args, ty}` (callers must `peel()`),
`AliasRef{..}` (a recursion back-edge, or, since 57029ce4, a utility type
applied over a type parameter, `AliasRef{mangled: prelude("Partial"), ..}`),
`NonPrimitive` (TypeScript's `object`), `KeyOf(Box<Type>)` and
`IndexedAccess{object, index}` (tsc's IndexType and IndexedAccessType, only
while an operand mentions a type parameter; both lower like a type
parameter, SUB-2142), and since 1459060e (SUB-2265, CD-004) `Mapped{key,
constraint, name: Option<Box<Type>>, template, optional, readonly}` (with
`MappedModifier::{Keep, Add, Remove}`; `key` the variable `name` and
`template` name as `TypeVar(key)`), `Conditional{check, extends, infers:
Vec<String>, infer_constraints: Vec<Option<Type>>, true_ty, false_ty}` (each
name of `infers` a `TypeVar` in `extends` and `true_ty`; `infer_constraints`,
since 041ff024, SUB-2508, CD-031, its constraint by position, empty where no
name has one), present only while they mention a type
parameter, and `Intersection(Vec<Type>)` (at least two members, flat,
deduplicated in operand order, built by `Type::intersection`; one with a
primitive member is used as that primitive: `peel` reads `string & {
brand: true }` as `string`). The three lower like a type parameter but a
primitive intersection; `is_type_operator` and `lowers_to_erased_slot` say
so, except for a callable intersection of functions (an overload set,
`is_callable_intersection`). Their bound names differ from every type
parameter in scope.

- A concrete utility application evaluates (`utility_types.rs`): the object
  results of `Partial`, `Required`, `Readonly`, `Pick` and `Omit` are
  labelled `Alias`, the others bare (`Uppercase<string>` is `Alias {
  Uppercase, [string], ty: string }`).
- Methods added at 57029ce4: `holds_undefined`, `has_type_parameter_member`,
  `names_undefined`, `indexed_access`, `indexes_by_name`,
  `lowers_to_erased_slot`, `is_utility_application`, `is_type_operator`;
  at b13b1727: `intersection`, `unboxed_union_primitive`, `is_boxed_union`,
  `IndexSignature::is_string`.
- `TypePredicate { parameter_index, asserted_type, kind: PredicateKind }`
  (`types.rs:286`, 7aca78d9, SUB-2276, CD-012): `PredicateKind::{Guard,
  Asserts, AssertsTruthy}`, `Guard` by default and not serialized, so a
  guard reads and writes as before; an assertion returns `void`.

- `IndexSignature { string_keyof_includes_number: bool, key: Box<Type>,
  value: Box<Type>, readonly: bool }` (`types.rs:185-192`). `key` and the
  flag are `#[serde(default)]` (`Type::String` and `false`). `key` is the
  key domain: `string`, `number`, a template literal with an infinite part,
  or a union of these (`infer/records.rs:2249-2258`). An annotated index
  signature sets the flag, so `keyof` gives `string | number`.
  `IndexSignature::read_ty` is `V`, as in tsc's `--strict`: a missing key
  is a missing value (row `missing-value`), not `V | undefined`.
- `TemplateLiteral` behaves as a string (`primitive_behavior` is `String`).
  Construction normalizes it through `property_keys::normalize_template`:
  literal holes collapse and union holes distribute.
- `{}` and `object` lower as `unknown` (`Type::lowered`, `types.rs:1117`);
  codegen matches on `lowered()`. `object` has `{}`'s members and dispatches
  methods to prelude `Object`.
- `Type::union` (`types.rs:1491`) also drops a refinement `T & {}` next to
  `T`, drops `object` next to `{}`, and `widen_literal` drops union members
  that `{}` already holds.

Identity: `Package` compares equal always, so the mangled name is the
identity. `LiteralF64` uses bit equality and canonicalizes `-0`. There are
no `symbol` types; `keyof` and `T[K]` over concrete operands resolve to a
union or the property type, and a mapped, conditional or intersection type
the front end can evaluate is the type it evaluates to (an object type, a
branch, a refinement `T & {}`): `Mapped`, `Conditional` and `Intersection`
hold what stays generic (CD-004). Upstream's own parser at b13b1727 writes
none of the three (its `TypeAnnotationKind` has no `&`, conditional or
mapped syntax). Map, Set,
RegExp, Error, `MissingValueError`, Iterator and Temporal are prelude
`InterfaceRef`/`ClassRef`s.

`Shape::{Object{fields, index, more_indexes}, Array, Tuple, Union}` (`shape.rs:9`) is the
set of anonymous structural types that need Wasm GC subtypes. It is deduped
by `canonical_display`.

### 2.5 Narrowing and casts (`infer/narrowing.rs`)

`ReferencePath { root: BindingId::{Local{name, decl_scope}, Global(Mangled),
This}, chain: Vec<PathElem::{Field, Index(LiteralValue), Key(BindingId,
KeyKind)}> }` (`:8`, `:89`, `:119`). `CastInfo { from_ty, to_ty, cast_kind:
CastKind::{NonNull, Unbox, RefSubtype} }` (`:302-323`); `cast_info_for(from,
narrowed)` must stay in sync with codegen's `emit_narrowing_cast` (`:326`).
Narrowing is emitted as explicit nodes: `NarrowRegion` around then/else
blocks and switch-case bodies, `Narrowed` around the dependent operand,
`LocalNarrowRef` reads of a synthetic `#narrow_<N>` binding, and
`AssignLocal.narrowed_shadow_ty`. Codegen evaluates a `Narrowed`'s
`source`, casts it by `cast_info` (`emit_narrowing_cast`: no instruction
where the two types have one representation, otherwise a cast that traps
on a value of another representation; no test of the value) into a local
named by `binding`, and emits `inner`, whose `LocalNarrowRef` reads that
local; the binding's scope is `inner` (`function_emitter/expr.rs`,
`TypedExprKind::Narrowed`). This compiler writes every narrowed read of a
name that way, one `Narrowed` a read, from the type the pin's checker
recorded at the read, and no `NarrowRegion` (INT-006, D-228);
`decl_scope` is read by no pass after inference.

### 2.6 What codegen relies on being pre-resolved

Codegen "never re-infers". The producer must supply all of the following.

- Calls: dispatch kind, callee mangled name, declaring interface identity
  (`iface`), `Dispatch` from the dependency declaration, `type_args`,
  per-argument `is_generic` boxing flags, and `return_cast`.
- Arguments: defaults are already spliced (`DefaultValue` materialized per
  call), the rest argument is packed into an array, and `args.len() ==
  params.len()`. The originals are kept in `authored_arguments`. A spread
  argument is a synthetic array and its index reads, listed in
  `call_spread_values`, `tuple_call_spread_sources` and
  `call_spread_index_reads` (§2.1). As codegen reads them at the pin
  (`function_emitter/expr.rs`; this compiler writes them so since INT-044,
  D-315): a spread into the rest parameter is a `Spread` element of its
  packed array; an expression in `tuple_call_spread_sources` is evaluated
  once and held in a slot until its call ends (`emit_expr`), so the reads
  of an array of a call's arguments share it; a read in
  `call_spread_index_reads` gives `undefined` past the array's end (a
  parameter of an `OmittedNumber` or `OmittedString` default, which tells the
  two apart, gets its default, or the choice of the read and the default by
  the array's `length`, a `Ternary`: INT-155, D-1109); a call
  that passes no argument evaluates and drops its `authored_arguments`
  after its callee (`emit_discarded_call_arguments`, of `Call`,
  `GenericCall`, `IntrinsicCall`, a closure's and a method's call), and a
  live member call takes the authored arguments in place of `args`.
- Missing reads: the retyped reads and bindings and their tables
  (`widened_missing_reads`, `widened_bindings`, `maybe_missing_locals`,
  `missing_reads_undefined`); codegen decides each read from
  `source_type` and these.
- Element and slot types: `element_ty` and `element_types` on literals,
  `elem_ty` and `target_ty` on assignments, `result_ty` per chain part, and
  `discriminant_ty` on `Switch`.
- Object literals: the canonical field layout (declared types and optional
  flags) as well as the source evaluation order.
- Enum member values, inline.
- Narrowing regions and casts with their `CastKind`, and runtime cast checks
  as `Cast.check`.
- Runtime validators: `runtime_type_tests`, `runtime_field_guards`,
  `runtime_class_*`, and `FieldNarrowingCheck`s on class fields.
- Exhaustiveness (`exhaustive_switches`) and `ForOfKind`.
- Shapes (`TypedAst.shapes`, collected after inference with limits).
- Mangled names on every global, function, type and enum (`mangle.rs`: `pkg#sym`
  for public symbols; `mod:pkg#module#sym` for internal module symbols;
  `extend`; `static_member` = `C#static#m`; `closure_cache` = `f#<closure>`;
  `finalizer_argument` = `pkg#finalizer:argument`, `mangle.rs:44`; scripts
  are package `main`).
- Lifted block-local type names: a type declared in a block is keyed
  `<Name>%<block start>`, or `<Name>%<block start>%<lifted count>` when it
  takes lifted outer type parameters, which references pass explicitly
  (`Box%12%1<T>`). The key is part of the type's mangled name
  (`lower_local_types.rs:1-22, 34-40`).
- Property setter calls: `recv.p = v` on a prelude interface that declares
  a setter becomes a call of `<iface>#@set:<p>` (`mangle::property_setter`,
  `mangle.rs:91`).
- `Intrinsic::ToObject` around a `{}` value flowing into an object type.
- `postfix_operand_types` for postfix `++`/`--` on a narrowed binding.
- `inherited_static_receivers` for statics named through a subclass.
- `GenericMethodCall.type_args` for runtime-generic host methods.
- `VirtualCall` results with a known return type wrapped in a `Cast`.
- `method_signature` on bodyless optional-method class fields.
- For packages: `finalizer_argument` for a valid `finalizer` export, and
  `test_exports` for a `WithTestModules` build.
- Property reads by the interface's dispatch (`infer/expr.rs`
  `infer_field_access`; codegen `emit_interface_property`), three ways:
  for `Dispatch::Direct`, `InterfacePropertyAccess` names the getter of a
  host interface (`String#length`), called on the receiver; for
  `Dispatch::Static`, the same node reads a constant global named by the
  interface and the property (`NumberConstructor#MAX_SAFE_INTEGER`) and
  the receiver is not emitted, so its effects are lost (an upstream
  defect: the lowering gives the receiver, whatever expression it is;
  row `static-property-receiver`, SUB-2245); an interface
  dispatched through a vtable (`Dispatch::VTable`: a user's interface, a
  file's `Stat`) has no getter, and its property is a `FieldAccess`, as an
  object's field. Codegen fails on the first form for a vtable interface,
  and on a chain's `InterfaceProperty` part for a vtable or a static one
  ("interface property getter recorded during the dependency-import
  pass"; found by INT-014). A value of a static interface is emitted by
  its type (`emit_static_value`), also where a guarded global is read
  (row `static-binding-tdz`).
- A value of a `Dispatch::Static` interface type is not carried: codegen
  uses the built-in wherever one is read, called or passed, so a value of
  another type that TypeScript lets into such a place is used as the
  built-in (an upstream defect: the lowering moves the value as
  TypeScript's structural types let it; row `static-interface-value`,
  SUB-2252; found by INT-014).
- A function type anywhere in the tree's types is a closure signature
  to codegen, of `MAX_CLOSURE_ARITY` (255) slots at most ("closure
  signature has 256 parameter slots"): also one the lowering takes from
  a declaration, an interface's method or member in its runtime test and
  a rest parameter's element, and one a tree's types only reach: through
  a callee's parameter and result types and the interfaces, classes and
  aliases they name, and the arity of a compiled package's function
  (`runtime_functions`) and of a vtable interface's or a class's method
  (upstream's front end reports each at the use,
  `typechecker/infer/closure_arity.rs`). The lowering applies no such
  limit: a callable lowers whatever its arity, a script's own and a
  declaration's, and codegen's `Limit` is an upstream defect (row
  `closure-arity`, I-089, SUB-2254; D-190, D-192). Past
  Wasm's own implementation limits codegen returns a module the engine
  does not load (row `module-limits`, I-088, SUB-2253).
- The entry shim (`__main_output`, `codegen/mod.rs`) calls `main` with no
  argument: a `main` with parameters is upstream's rule `main_required`'s
  error, and a generic `main`, which that rule lets through, compiles to
  a module that does not load (an upstream defect: the lowering gives a
  generic `main` as any generic function; row `generic-main`, SUB-2248;
  found by INT-014).
- `IntrinsicCall(JsonStringify)`: where the argument's type may give
  `undefined` (`may_stringify_undefined`: `undefined`, `void`, `unknown`,
  a type parameter, a function, a constructor value), codegen computes
  `string | undefined` and coerces it to the node's type
  (`emit_stringify`, `codegen/function_emitter/json.rs`): a node typed
  `string`, as TypeScript types the call, throws `MissingValueError` on
  `undefined` (O-126, SUB-2262; rows `json-stringify-undefined` and
  `json-stringify-result`), and one listed in `widened_missing_reads`, as
  a read that may find no value is, gives `undefined` (D-1057).
- Method calls: a non-generic method whose parameter or result is a type
  parameter, `unknown` or a union is a `GenericMethodCall` whose
  `is_generic` flags box those arguments and whose `return_cast` is the
  declared result (`infer_method_call`, `needs_box`); a call of a value
  with a call signature is its method `@call`. A method of a generic
  interface, or one with type parameters of its own (`map<U>`, a generic
  construct signature), boxes only what its declaration types by a type
  parameter itself (`Type::lowers_to_erased_slot`) and casts a result
  that is one, `unknown` or a union (`infer_generic_method_call`); it
  passes its own type arguments in `type_args` where its interface is a
  program's or a caller's, or where its package lists it in
  `runtime_generics` (`Response#json<T>`), and none otherwise. A generic
  function of a package and a generic class's constructor are a
  `GenericCall` with every type argument (`infer_generic_call`,
  `infer_new`). The lowering writes these since INT-036 (D-291).
- Calls a value's type decides (upstream's `infer_call`): a value of a
  type parameter is viewed through its bound (`constraint_receiver`: a
  `Cast` to the refinement, no check); a value of a union of function
  types is cast with no check to the function type of the union's
  signature (`cast_up_to_union_signature`), then called by
  `CallClosure`; a union with an interface member is a `MethodCall` of
  `submilli:prelude#Object`'s `Member::CallSignature` on the value. The
  lowering writes these since INT-042 (D-301), the signature the
  checker's (`getUnionSignatures`). A `new` of a union is a `MethodCall`
  of `Object`'s `Member::ConstructSignature` on the value, which the run
  time constructs through the value's own constructor since `5014b100`
  (CD-015, SUB-2394, §16.2); the lowering writes it since INT-043 (D-309).
- Tagged templates (CD-016, §17.1): `` tag`a${x}b` `` is the call node its
  tag takes (each of the above), whose first argument is the site's
  `TemplateObject { cooked, raw }` of the type `readonly string[]` and
  whose other arguments are the substitutions, bound to the tag's
  parameters as written arguments are. The lowering writes it since
  INT-045 (D-341): one node a site (a dispatch holds it as an argument),
  the cooked strings the template's values (`None` for a part with an
  escape no string holds), the raw strings its source text with `\r\n`
  and `\r` as `\n`, both as `literal_text` writes literal text; a value
  of the type `TemplateStringsArray` (a generic tag's type argument) is
  refused (EXT-001).
- `delete` of an optional property (CD-009, §15.1): `DeleteField {
  receiver, name }` of `Type::Boolean`, the receiver the value as it is
  (never a view through a bound: codegen boxes it and calls
  `ObjectConstructor##deleteField` with the name). The lowering writes it
  since INT-035 (D-310) where the checker resolved the operand's property
  with the `Optional` flag (a property access, a literal key, or a key of
  one literal type held after the receiver, `Sequence { const #member_n =
  receiver; key; } #member_n`); anything else TypeScript accepts is
  STC0008 (row `delete`). By default no program has one: the gate rejects
  every `delete` while the Cargo feature `delete` is off (STC0599, PRF-366,
  D-1869).
- Predicates: a call of a type guard or of an assertion carries the
  callee's predicate with the asserted type at the call's type arguments
  (`type_predicate`, which codegen ignores); a function's is
  `TypedFunction.type_predicate`, with `return_type` `Boolean` for a
  guard and `Void` for an assertion, and a closure's is in its function
  type (CD-012's `PredicateKind`). An optional method (`MethodSig.
  optional`) called by a plain `MethodCall` throws `TypeError: Value is
  not callable` where it is absent (measured at the pin, INT-036).
- Optional chains (INT-062, D-403): the lowering produces no
  `OptionalChain`. A `?.` whose value TypeScript types as maybe nullish
  (`getNonNullableType` changes it, D-404) is a `Sequence` that holds the value in a `Const` of a temporary
  (`#chain_n`) and a `Ternary` on `#chain_n === undefined` (or `=== null`,
  or both under `||`, as its type holds them), whose `then` is `Undefined`
  (`Boolean(true)` for a `delete`) and whose `else` is the rest of the
  chain, the plain accesses on a `Cast` (no check) of the temporary to the
  value without `null` and `undefined`; each later testing `?.` holds the
  form before it. A `?.` of a value never nullish is the plain access;
  of a value only ever nullish, `EffectThen` of the value and `Undefined`.
  `runtime_source_types` and `runtime_chain_types` stay empty, as
  upstream's own front end leaves them: the back end's runtime-values
  pass fills them, the first for every widened expression, the second for
  each `OptionalChain` (`codegen/runtime_values/rewrite.rs`).
- Classes (INT-024, D-414): a class of the script's top level with no
  `extends` and no type parameters is a `TypedTypeDecl::Class` (its
  parameter properties first, `auto_assigned`, then its fields in source
  order with their initializers; its constructor, with its defaults in
  `parameter_default_prologues`; its methods and accessors; its statics'
  visibilities and static fields; `implements`) and a `TypeKind::Class`
  entry of the script's package. Where it is declared, its
  `class_declaration_points` entry (the index of the next top-level
  statement), then its static fields' initializers, each an
  `AssignGlobal` of a `GlobalKind::Const` global `<C>.<f>`
  (`<class>#static#<f>`, in `rebindable_globals` unless `readonly`); a
  static method is a `TypedFunction` `<C>.<m>` (`<class>#static#<m>`).
  `new C(…)` is `Call` of `<class>#constructor`; an instance's property is
  `FieldAccess` and `AssignField` (an accessor's too), its method
  `MethodCall { iface: <class> }`; a static field is read as its global
  and written by `AssignGlobal` or `PostfixUnary`'s global target, a
  static method called by `Call`; `this` is `This` of the class's type;
  `x instanceof C` of a class of the script or of the global scope is
  `InstanceOf`. The class tables are built from the entry as for a class
  of the global scope (an accessor's property is no field of
  `runtime_class_fields`).
- Inheritance (INT-063, D-419 to D-423): a class's base, of the script or
  of the global scope, is `ClassExtends { parent, args: [] }` of the
  entry and the declaration, whose `fields`, `methods` and `accessors`
  are its own; a class with no constructor takes its base's entry's
  `constructor` and `constructor_visibility`, and its declaration's
  `inherited_ctor_params` (named at the class, each omittable one of its
  slot with `undefined`). `super(…)` is `SuperCtorCall { parent }` of
  `void`, its arguments bound to the base's constructor; `super.m(…)` is
  `SuperMethodCall { owner }` of the class that declares `m`; in a static
  member, the `Call` of the base's static function. A member a subclass
  inherits is read and called through its instance as through the
  base's (`FieldAccess`, `MethodCall { iface: <declaring class> }`); a
  static through a subclass is the base's global or function, with an
  `inherited_static_receivers` entry of the subclass at that
  expression. An abstract method is a `TypedClassMethod` whose body
  throws a `TypeError` (`new TypeError(…)` of the prelude), an abstract
  accessor a `TypedClassAccessor` of such a body; an abstract property,
  and what reaches an abstract member no class implements, are refused
  (D-423). A field that narrows the topmost data field of its name
  above it carries a `narrowing_check` (`NonNull`, `Shape` or
  `Substituted`, never `Interface` or `Representation`; its class's
  `TypeKind::Class::narrowing_checks` too), as upstream's front end
  writes it (row `field-redeclaration-narrowing`, O-163, INT-121,
  D-681); `runtime_field_guards` stays empty for the script's classes. An interface whose base is a class holds the class's members
  and no `extends` entry for it (D-420).
- Class members (INT-066, D-424, D-425): a static accessor's halves are
  `TypedFunction`s `<class>#static#<p>#<get>` and `<class>#static#<p>#<set>`
  (each mark a segment of its own, which no name a source writes is, as
  `mangle` escapes a name's `#`, §24.1), whose calls codegen guards before
  the class is declared by that name (`init_guard`); the declaration's
  `static_methods` lists the class's own static methods alone, each by its
  name (D-996). Their `Call`s the property's reads and
  writes are (a write's value held, the setter's call its store); a static
  block is a `Block` among the top-level statements where the class is
  declared, in the order of the source with the static fields'
  initializers, and `this` there and in a static field's initializer names
  the class (its statics' globals and functions); a static method read as
  a value is `FunctionRef` of its function (an `inherited_static_receivers`
  entry where read through a subclass); an optional method is a method of
  `MethodSig.optional` (`c.m?.()` its `MethodCall`), a bodyless one a
  `TypedClassField` of `method_signature` and `FieldSig.method`; a
  computed name of a literal names its member; a key of several names of
  a class's instance or of a class is a `Ternary` chain (a write an `If`
  chain) of the key's name over the members' reads, with the receiver and
  the key held; a key of one name that is no literal runs before the
  static's read (`EffectThen`) or the method's call (held with the
  receiver); a union of subclasses' instances is viewed as their base's
  (`Cast` with no check, an upcast), an intersection with an instance as
  its part, a narrowed `this` held and narrowed; `super.x` of a field
  written is the instance's `AssignField`.
- Statics per class (INT-069, D-435; INT-074, D-492): a static member
  that reads `this` has a copy in each subclass, a static function of it
  (`<class>#static#<m>#<copy>`), its `this` that class; a static a copy reaches below the
  checker's is read at its own type and held at the checker's in a
  `Sequence` of a `Const` (`#redeclared_n`), which the back end converts
  as it does an argument; `new this(…)` of a copy is the `Call` of the
  running class's `#constructor` so viewed; an own property of a class
  over an inherited static (a field, an accessor a `super` write defines
  it over, or its own redeclared field read before its initializer) is a
  value global and a `present` global behind a static accessor of the
  class (`<p>#<own>#<get>`, `#<set>`, and `#<own>#<define>#<set>` over an
  accessor), its initializer's `AssignGlobal` then `present`; a `super`
  write JavaScript rejects is the held value, then a `Block` of one
  `Throw` of `new TypeError(…)`.
- Generic classes (INT-064, D-437): a class's type parameters are the
  `generics` of its entry and of its `TypedClassDecl` (bounds lowered), a
  method's own its `MethodSig`'s and `TypedClassMethod`'s, a static
  method's its function's; every type of the members and bodies names
  them by name (`TypeVar`), `this` the instance at the class's own
  (`B<T>`), and a method's parameter of its class's name is named apart
  (`T%<index>`). `new` of a generic class is `GenericCall` of
  `<class>#constructor` with the checker's type arguments; a member's call
  at an instantiation is `GenericMethodCall` (the method's own type
  arguments; `return_cast` where the result is a type parameter) or
  `MethodCall`, as for a generic interface; a base is `ClassExtends {
  parent, args }` at the checker's base type's arguments, and a class with
  no constructor takes its base's parameters at them. A receiver of a union
  of instances of one generic class is viewed (`Cast`, no check) as the
  declaring class's instance every part is, or at the union of their
  arguments where the checker proves it. `instanceof` names the class at
  `unknown` arguments. `c[k]` of a class's instance by a key of a type
  parameter is `IndexAccess`/`AssignIndex` by the key's name at `C[K]`
  (row `class-generic-key`; a method the key may name only called or
  tested, D-438). `super.m(…)` of a method with type parameters of its
  own is refused: `SuperMethodCall` has no type arguments (CD-026,
  `Proposed`). A pattern of a union of classes' instances reads through
  the declaring class's view, as the read by name. The class tables (`runtime_class_fields`,
  `runtime_class_contexts`, `runtime_field_guards`) are those of every
  instance type, as for a class of the global scope; no field carries a
  guard (D-421), so `FieldNarrowingTest::Substituted` is not written.
- Callables read as values: a top-level function, of the program or of a
  package, is `FunctionRef { mangled }` at its declared signature, whose
  closure codegen builds once per function and caches in a global
  (`emit_function_ref`), so every read is one value; a non-generic method
  of an interface of `Dispatch::Static` read off a namespace's or a
  class's value is the `FunctionRef` of `<iface>#<name>`, which takes the
  method's parameters with no receiver (`namespace_method_as_value`,
  `infer_class_static_access`). An intrinsic has no function to refer to
  (`JSON.stringify` is "only the call form"), and "method values cannot be
  extracted" (`infer_optional_chain`): upstream's front end refuses both.
  The lowering writes the first two since INT-052 (D-353), the second
  only off the built-in itself (a name of the global scope), a generic one
  too (codegen binds its type arguments at an `InstantiateFunction`, the
  runtime-generic `session.get` its descriptor; where the conversion packs
  fixed arguments into a host generic function's rest parameter,
  `[[1], [2]].map(Array.of)`, the back end misruns it, I-273), an intrinsic as a
  function of the tree that calls it, and a method read off a value as a
  `Closure` that throws `TypeError` (`Throw` of the `Call` of
  `TypeError#constructor`) where the read is only tested.
- A function's `length` is `InterfacePropertyAccess { iface:
  submilli:prelude#Function, name: length }` of type `number` (upstream's
  `infer_field_access`, "A function's `length`", whose getter is
  `Function#length`); the lowering writes it since INT-053 (D-355). A
  value of an intersection of a function type and object types (a
  hybrid, `assignable::hybrid_parts`) is called through its function part,
  which codegen unwraps where the value is a callable shape
  (`emit_unwrap_hybrid`); the lowering views it with a `Cast` to the
  intersection's refinement by the part.
- Template literals lowered to concatenation with `IntrinsicCall(ToString)`.
- `new` lowered to `Call` of `#constructor`.
- Destructuring already lowered (by `lower_patterns` on the AST), and
  block-local types lifted to module scope (by `lower_local_types`).
- Pre-desugar forms (`For`, `ForOf`, `DoWhile`, statement-position postfix)
  are expected and handled by `desugar`.
- `capture` fills `boxed` and `captured`, so the producer leaves them
  `false` and empty.

### 2.7 Validation and invariants

There is no full TypedAst validator.

- Before inference, `infer_with_transitive_checked` (through
  `infer_with_transitive_for_owner_checked`, `infer/mod.rs:122-144`)
  validates the input AST: `ast.validate_source` (`source_validation.rs`,
  spans), `tree_height::check_syntax` (height at most 256),
  `validate_lowered_patterns` (`infer/mod.rs:1541`: no `LetPattern`,
  `ConstPattern`, `ForOfPattern` or pattern params remain),
  `validate_lowered_local_types` (`infer/mod.rs:1516`: an `Ast` that declares
  an `interface`, `type` or `enum` in a block must carry
  `lowered_local_types`, else `CompilerFailure::Internal`), and
  `check_declaration_types` on every dependency.
- On the TypedAst, `tree_height::check_typed` (height at most 1,024) runs at
  infer end, in `check_script`/`check_package`, and at codegen entry
  (`codegen/mod.rs:853`). Each part of an `OptionalChain` is a level of
  its own below the chain (`tree_height.rs` `chain_parts`: codegen nests
  each part in the one before it), beside the base's.
- Arena reads are checked. A bad id is `CompilerFailure::Internal`, and so is
  a missing codegen registration (`codegen/invariant_tests.rs`,
  `tests/checked_typed_phases.rs`).
- Phase input contract (`typed_ast.rs:906-931`; Q02, "Fixed on branch" in
  `plans/sub-633-panic-inventory.md:73`): public phase APIs accept only
  compiler-produced trees at the right stage; hand-built trees are not
  supported inputs. Every embedded `Type` must stay within `MAX_TYPE_DEPTH`
  and `MAX_TYPE_NODES`, which the arena check does not verify. Phase work
  and destruction must run on a `COMPILER_STACK_BYTES` stack.
- The codegen runtime-testable allowlist is `runtime_type_is_testable`
  (`pub(crate)`, `typed_ast.rs:1414`; body at 1395-1431).

---

## 3. PackageDeclaration (`package_declaration.rs`, 1,790 lines)

### 3.1 Structure (serde; `:49-84`)

```
PD { runtime_functions: BTreeMap<Mangled, RuntimeFunction{params, ret}>,
     runtime_globals: BTreeMap<Mangled, Type>,
     package_name: String,            // also the Wasm import-module name
     virtual_dispatch: Option<VirtualDispatch>, // @mcp/<server> or @tools
     values: BTreeMap<String, ValueSymbol>, types: BTreeMap<String, TypeSymbol>,
     runtime_types: BTreeMap<String, TypeSymbol>,   // hidden, every module
     runtime_generics: BTreeSet<Mangled>, shapes: Vec<Shape>,
     namespaces: BTreeMap<String, NamespaceSymbol>, // prelude only (Math; Temporal in submilli:temporal)
     closure_caches: BTreeSet<Mangled> }
VirtualDispatch::{ Mcp{server: String}, Tools }   // :17-22; package_name(), host_module()
ValueSymbol { name, mangled_name, declaration_span, kind: ValueKind }
ValueKind::{ Function{generics: GenericParameters, params: Vec<Param>, ret,
               type_predicate, doc},
             Let{ty, doc}, Const{ty, doc} }
GenericParameters { names: Vec<String>,                  // :980, SUB-2145
                    constraints: Box<BTreeMap<String, Type>> } // bounds by name
  // Deref<Target = [String]>, IntoIterator over &names, unconstrained(names);
  // serializes as an object, not an array
Param { name, ty, default: Option<DefaultValue>, optional, rest }
DefaultValue::{Undefined, Number, OmittedNumber{omitted, undefined},
               OmittedString(String), String, Boolean, Null, EmptyArray,
               EmptyObject, GlobalConst(Mangled),
               EnumVariant{enum_mangled, variant, value}}   // :902-940
TypeSymbol { name, mangled_name, declaration_span, kind: TypeKind }
TypeKind::{ Interface{extends: Vec<Type>, generics,                          // :1042
              methods: BTreeMap<_, MethodSig>, properties:
              BTreeMap<_, PropertySig{ty, readonly, optional, intrinsic, doc}>,
              index: Option<IndexSignature>, more_indexes: Vec<IndexSignature>,
              dispatch: Dispatch::{Direct, Static, VTable}, doc},
            NumberEnum{variants, doc}, StringEnum{variants, doc},
            Alias{generics, ty, doc},
            Class{generics, fields: BTreeMap<_, FieldSig{ty, visibility, readonly,
              optional, method, doc}>, narrowing_checks, methods, method_visibility,
              accessors: Vec<AccessorSig::{Getter, Setter}>, constructor: Vec<Param>,
              constructor_visibility, statics, static_visibility, static_fields,
              extends: Option<ClassExtends{parent, args}>, implements, doc} }
MethodSig { overloads: Vec<MethodOverload>, optional, generics: GenericParameters,  // :1167
            params, ret, predicate, doc }
MethodOverload { generics, params, ret, predicate }             // :1187
  // Interface, Alias and Class `generics` are GenericParameters too
NamespaceSymbol { name, mangled_prefix, declaration_span, values, types, namespaces, doc }
```

`DocComment { span, summary, params, returns, capabilities: Vec<DocCapability>,
throws, deprecated, examples, unknown_tags }` (`doc_comment.rs:14-24`) rides on
every symbol. `@capability` tags drive capability schemas and rules. A
script's tree carries the doc of each declaration and member upstream's
parser attaches one to, read by the contract's `parse_doc_comment` (INT-118,
D-664, `lowering/docs.rs`); a package's declaration copies them from the
tree's declarations onto each type, member, static and signature
(INT-007, D-718), with the signatures the tree copies from a class's
symbol (`TypedClassDecl::static_fields`), which upstream's front end fills
too.

Serialization notes:

- `virtual_dispatch` is `#[serde(default, skip_serializing_if =
  "Option::is_none")]` and serializes externally tagged
  (`{"Mcp":{"server":"x"}}` or `"Tools"`). `package_name()` gives
  `@mcp/<server>` or `@tools`; `host_module()` gives `submilli:mcp` or
  `submilli:tools`.
- `DefaultValue::OmittedString` replaces only an omitted argument, not an
  explicit `undefined` (`DefaultValue::replaces_undefined()`, `:942`).
- `FieldSig.method` (`:1343`, skipped when `false`) marks a bodyless optional
  method that a subclass may override with a method.
- `IndexSignature` (with `key` and `string_keyof_includes_number`, §2.4)
  is serialized in `TypeKind::Interface.index` (`:1056`), `Type::Object.index`
  and `Shape::Object`, and the signatures beside it in their `more_indexes`
  (CD-013, skipped when empty). `Type::TemplateLiteral` and `Type::NonPrimitive` can
  appear wherever a `Type` is serialized, and `InterfaceCarrier::
  RegExpMatchArray` in a `FieldNarrowingCheck`.
- `TypeKind::Interface.extends` (1fe809b2, SUB-2282, CD-005; skipped when
  empty) holds the declared bases in source order, in the interface's own
  type parameters; `methods`, `properties` and the index signatures keep
  every member the interface resolves, its bases' included.
- `MethodSig.overloads` (1fe809b2; skipped when empty) holds a method's
  other signatures, in overload-resolution order after its own;
  `MethodSig::signatures` gives all of them. Upstream writes them for an
  interface's member of an intersection of function types.
- `PD::static_interface_of` and `collect_static_value_bindings` (c303ebed)
  find the bindings of `Dispatch::Static` interfaces that hold live values.
- `GenericParameters` keeps a bound beside each name, so an exported
  signature keeps its parameters' bounds, unused ones included (8e1bf74f).
  The type visitors (`value_types`, `type_symbol_types`, `method_types`,
  `PackageShapeCollector`) walk the bounds and `KeyOf`/`IndexedAccess`
  operands, so `check_type_limits` and `collect_shapes` see them. Exported
  signatures keep `KeyOf`, `IndexedAccess` and utility `AliasRef`s.

### 3.2 Production

- Scripts produce no declaration. `PD::from_typed_ast` exists (`:113`) for
  single-file use.
- Packages (`infer_package_checked`, `infer/mod.rs:386-814`): external
  packages lose their `finalizer` export first (`PD::without_finalizer`,
  `package_declaration.rs:107`; `infer/mod.rs:399-402`); modules are
  inferred in `import_graph::topo_order`.
  - Every module's types go to `runtime_types`, with class statics stripped
    (`:712-728`).
  - Only the root module's exports become `values`/`types` (`:730-743`), and
    `TypedAst.exports` holds the root public exports. A root `finalizer`
    export stays in the package's own `values`; its argument check is
    recorded in `TypedAst.finalizer_argument` (`record_finalizer_argument`,
    `:734`).
  - Each non-entry module's exports go to `TypedAst.internal_modules`
    (`:750-753`).
  - `runtime_generics` collects generic functions and re-exports.
  - `refresh_shapes()` (`:792`).
  - Codegen later fills `runtime_functions`, `runtime_globals` and
    `closure_caches` (`compile.rs:1067-1069`).
- Hand-written producers: the prelude (`runtime/prelude/declaration.rs`,
  merged with Rust-side value symbols at `:247`), host and internal packages
  (including `submilli:tools`), stdlib modules
  (`stdlib/*/package_declaration()`, including `submilli:variables`),
  `submilli:test`, and the MCP and `@tools` catalog
  (`submilli-shared/src/mcp/catalog.rs`, built from JSON Schema).

### 3.3 Consumption

- Inference: `packages_by_name` (importable) and `type_only_packages`
  (transitive; `import` from them is an error) (`infer/mod.rs:158-161,
  249-258, 451-462`). `populate_prelude` puts prelude globals in scope, and
  `populate_imports` resolves bare specifiers (`infer/imports.rs:225+`). A
  dependency's reserved `finalizer` export is hidden from every consumer but
  its owner (`infer/mod.rs:145-155, 399-402`).
- Codegen: every dependency declaration, to build Wasm imports and to
  reconstruct imported class layouts. Missing transitive declarations show up
  at link time as "imported global type mismatch" (`compile.rs:807-817`).
- Rules (`rules/declarations.rs` `TypeDeclarations::for_script/for_package`).
- Capability and authority analysis.
- Discovery rendering: `packages::render_declarations` produces `.d.subm`
  text one way. Nothing parses declaration text back in.

### 3.4 Serialization and limits

- Serde JSON in artifacts (`package-declaration.json`). f64 values use
  `artifact_f64` encoding. The `ARTIFACT_SCHEMA_VERSION` history is at
  `artifact.rs:13-45` (v12: the finalizer argument export; v15:
  `RegExpMatchArray` narrowing metadata; v17, 8e1bf74f: `generics` as
  `GenericParameters`, an object; v19 at b13b1727).
- `check_type_limits()` (`:261`) runs `check_namespace_limits`
  (`MAX_NAMESPACE_DEPTH` 128, `MAX_NAMESPACE_NODES` 65,536,
  `MAX_NAMESPACE_PATH_BYTES` 1 MiB) and `type_size::check` on every contained
  type (nodes at most 65,536, depth at most 512; a template literal with
  inconsistent parts and substitutions is `TypeTooLarge::InvalidTemplate`).
- `infer::check_declaration_types` (`infer/mod.rs:2023-2052`) maps a failure
  to `CompilerFailure::Limit` ("package `X` declares a type beyond a compiler
  limit", help "rebuild the package with a compiler that enforces the same
  limits"), or to `Internal` on allocation failure. It runs at the start of
  `infer_with_transitive_checked`, `infer_package_checked`,
  `compile_package_sources` and `compile_package_test_checked`.
- `NamespaceSymbol` has a non-recursive `Drop`.

---

## 4. Diagnostics

### 4.1 Shape (`diagnostics.rs:4-18`)

```
enum Severity { Error, Warning }
struct Diagnostic { severity, span: Span{file: FileId, start: u32, end: u32},
                    message: String, help: Vec<String>, notes: Vec<(Span, String)> }
```

- There is no error code, no category, no fix-it edits and no serde.
- `help` holds free-text unanchored blocks, often several lines (lifted
  declarations, signatures, rewrites).
- `notes` are span-anchored secondary locations.
- Reserved `FileId`s for built-in doc spans: `PRELUDE = u32::MAX` down to
  `SKILLS = u32::MAX-23` and `VARIABLES = u32::MAX-24` (displayed as
  `submilli:variables`), and `COMPILER = FIRST_RESERVED = u32::MAX-25` for
  spanless fatals (`span.rs:14-44`).

### 4.2 Rendering

- Text, rustc style (`diagnostics.rs:105-146`): `error: msg`, ` --> file:L:C`,
  a gutter with the source excerpt and carets, `help: ...` blocks, and
  `note: ...` blocks with their own excerpt. Output is bounded by
  `RenderLimits` (`rendering.rs`), with truncation marker `[diagnostic output
  truncated]`.
- APIs: `render`, `render_checked`, `render_with_limits`,
  `render_collection(_with_limits)`, `render_views` (for foreign diagnostic
  models via `DiagnosticView`), and `render_list`.
- JSON exists only in the server. `ExecuteError { kind: compile_error,
  message: <rendered text>, diagnostics: Vec<DiagnosticPayload{severity,
  line, column, message, notes: [{line, column, message}]}> }`
  (`submilli-server/src/domain/execution_error.rs:3-60`, re-exported by
  `submilli-server/src/error.rs`; built at `runner.rs:545-646`).
  `DiagnosticPayload.severity` is a `String` that serializes as before. The
  JSON drops `help`, end positions and codes. Help survives only inside the
  rendered `message`.

### 4.3 LLM-oriented features in place

- **Did-you-mean** (`did_you_mean.rs`): byte Levenshtein with threshold
  `max(len/3, 2)`, one best candidate. Used for identifiers, types, fields,
  members, packages and package exports.
- **Definition lifting** (`infer/format_definition.rs`): a failing member
  access prints the receiver type's declaration (with doc comments) as a help
  block. Prelude types lift their full `.d.subm` interface.
- **Signature lifting** (`infer/format_signature.rs`): arity and type errors
  print the callee signature with docs.
- **Structural diffs** (`infer/type_diff.rs`): "param 1: expected ..., got
  ..." and object field differences.
- **Fix-shape help**:
  - missing return type / initializer / `main`: a literal template;
  - `const` writes: "declare with `let`";
  - `any`: use `unknown` or a concrete shape;
  - `delete`: optional field or `Map.delete`;
  - dynamic index: `Record<string, V>`;
  - fallthrough: add `break`;
  - reserved word: rename example.
- **Nullability rewrite trio**: `x!` / `??` / `String(x)` / guard
  (`infer/diagnostics.rs:34-172, 326-490`).
- **Narrowing-invalidation hints** (plan 75.17a): a help plus a note pointing
  at the write or closure that killed the narrowing
  (`narrowing_invalidation_hint`, `:304-319`).
- **Member listings**: "valid fields: ..." for excess object-literal fields,
  and "exports: ..." for unknown package exports.
- **Package discovery**: "packages loaded for this compilation (not the full
  catalog): ..." plus "use your package-discovery tool ...";
  `available_modules_help_from_paths` for a missing root module.
- **Notes for the "why"**: "declared as `const` here"; "`Base` caught here";
  check-discipline chains.
- **Discovery tools outside compilation** (`packages.rs`):
  `unknown_member_message` ("name the head, then list what it actually has,
  so the repair is one edit", `:1013`), `suggest_filtered`,
  `package_correcting_message`, `builtin_no_import_note`, `bare_name_note`,
  `ambiguous_bare_name_message` and `builtins_pointer`.
- **Likely mistakes** (`typechecker/infer/likely_mistakes.rs`): tsc's checks
  for code that type-checks but is almost certainly a mistake (TS2872,
  TS2873, TS2869, TS2871, TS2774, TS2845).
- **Missing-import suggestions** (`import_suggestions.rs`,
  `ImportSuggestions`): import help enriched after compilation from all
  available packages, including ones left out of the compiler's import
  table; the server applies it to compile errors (`runner.rs:319-325`).
- **Cast-failure explanations** (`codegen/cast_diagnostics.rs`): a failed
  runtime `as` names what it expected and the failing `Record` key, and a
  failed cast of `null` suggests adding `| null` (f8b559ec). These are
  run-time error messages, not compile diagnostics.
- **Missing values** (SUB-2148): a read that finds no value throws
  `MissingValueError` with the repair in its message: "index 5 is out of
  range for `parts` (length 1); use `parts[5] ?? …` for a default, or
  `parts.at(5)` to count from the end", "key \"u42\" is missing from
  `byId`; use `byId[key] ?? …` or check `key in byId` first", "group N of
  `m` did not take part in the match; use `m[N] ?? …`", and for a local
  that held one, "`v` is missing: `byId[id]` on line L found no value"
  (row `missing-value` of `docs/divergences.md`).
- **Prompt guidance in messages** (f8b559ec): what the execute prompt used
  to say is in the messages (`parsed_json_read_help`, remedies in host
  errors). New checks use tsc's wording (TS2344 for a bound, TS2536,
  TS2502, TS2556 "A spread argument must either have a tuple type or be
  passed to a rest parameter").
- **Error budget**: the parser stops after `MAX_ERRORS = 20`
  (`parser.rs:10`) and the lexer after `MAX_LEXER_DIAGNOSTICS = 20`.

### 4.4 Verbatim examples (snapshots, `crates/interpreter/tests/snapshots/`)

The 12 snapshots below are byte-identical at `e983a4f3`, `ecfff0c7` and the
pin. The pin deleted five others with the behavior they showed: the `for…in`
suggestion of `Object.keys` (`for…in` is supported since 00868ded), the
three record-read explanations of `V | undefined` and the regex-capture help
(SUB-2148: a read is `V`, a missing one a run-time `MissingValueError`).

1. `diagnostic_snapshots__b3_unresolved_identifier_suggests_close_local`:
   `error: unresolved identifier \`pi2\`` / `help: did you mean \`pi\`?`
2. `..._b3_unknown_type_suggests_close_builtin`: `error: unknown type
   \`numbre\`` / `help: did you mean \`number\`?`
3. `..._b1_field_not_found_on_object`: `error: field \`z\` does not exist on
   \`{ x: number; y: number }\`` / help lifts the type `{ x: number; y:
   number; }`. With a near miss (docs `language.md:225-243`): `error: field
   \`amout\` does not exist on \`Credit\`` / `help: did you mean \`amount\`?`
   / `help: /** A credit added to a customer's account. */ interface Credit {
   ... }`.
4. `..._b5_fresh_object_literal_excess_field_help`: `error: object literal has
   unknown field \`firstNmae\` for the target type` / `help: valid fields:
   \`age\`, \`firstName\`` / `help: remove \`firstNmae\` or rename it to
   \`firstName\``, followed by a second diagnostic, `error: object literal is
   missing required field \`firstName\``.
5. `..._b2_call_arity_mismatch_lifts_anon_signature`: `error: expected 2
   argument(s), got 1` / `help: function add(a: number, b: number): number`.
6. `..._b5_function_type_assign_diff`: `error: expected \`(arg0: number,
   arg1: number) => boolean\`, got \`(arg0: string) => boolean\`` / `help:
   param 1: expected \`number\`, got \`string\``.
7. `..._null_tostring_offers_fix_trio`: `error: cannot call \`.toString()\`
   on a \`null\` value; narrow to a non-null type first` / `help: use a
   non-null value:` followed by `` `n!.toString()` — assert non-null (throws
   `TypeError` at runtime if it is not)``, `` `(n ?? "fallback").toString()` —
   provide a fallback``, `` `String(n)` — convert it, `null` included``, `or
   narrow first: `if (n !== null) { … }``.
8. `..._b4_const_reassign_local_help`: `error: cannot assign to const binding
   \`k\`` / `help: declare with \`let\` if reassignment is required: \`let k
   = …;\`` / `note: declared as \`const\` here` (with its own excerpt).
9. `..._b1_dynamic_object_index`: `error: objects can only be indexed by a
   string literal or a finite union of their keys` / `help: add a
   \`Record<string, V>\` annotation for arbitrary string keys`.
10. `..._multi_catch_unreachable_arm`: `error: unreachable \`catch\` clause:
    \`Derived\` extends \`Base\`, which an earlier clause already catches` /
    `help: reorder the clauses so the more specific error class comes first`
    / `note: \`Base\` caught here`.
11. `..._doc_unknown_tag_warns`: `warning: parameter \`a\` is undocumented
    (missing \`@param a\`)` and `warning: unknown JSDoc tag \`@parm\``.
12. `package_diagnostic_snapshots__caller_value_passed_on_after_the_check`:
    `warning: caller-supplied \`input\` is passed to \`deliver\` in \`send\`,
    which calls \`check()\` (and 1 more)` / `help: Read what the callee needs
    into \`const\`s and pass those; a value the caller supplies can change
    after \`check()\` approves it` / notes "`input` is a parameter of
    `send`", "`input.channelId` reaches `check()` here".

Observed with the installed `submilli 0.3.0` binary (Oct 6, older than
`e983a4f3`):

- `error: package \`submilli:fs\` does not export \`readFil\`` / `help:
  exports: \`DirEntry\`, ..., \`writer\``
- `error: package \`fs\` not found` / `help: packages loaded for this
  compilation (not the full catalog): ...` / `help: use your
  package-discovery tool to list available packages, or check the blueprint
  configuration`
- `error: \`any\` is not supported` / `help: annotate a concrete type instead
  — an object shape like \`{ id: string }\`, a named \`interface\`, or
  \`unknown\` (a safe dynamic type you narrow before use)`
- `error: the \`delete\` operator is not supported` / help (pin,
  `infer/expr.rs:2476-2482`): "keep runtime keys in a `Map` and remove one
  with `map.delete(key)`" or "declare the field optional (`x?: T`) and assign
  `undefined` to clear it"

### 4.5 What an LLM would still want

- Stable error codes, and their mapping to TS codes.
- `help` and end positions in the JSON payload.
- Machine-applicable fix-its (span plus replacement); every repair hint today
  is prose.
- Several ranked suggestions instead of one.
- Targeted messages for unsupported syntax. `async`, `await`, `for await`,
  `for…in` and `Promise` now have specific messages with a rewrite (§6).
  `var`, labels, class expressions, object-literal getters, prefix `++`,
  `function*`, intersections, conditional and mapped types, overload
  signatures and `namespace` still produce generic parse errors ("expected
  `;` after expression", "expected expression"), which with 0.3.0 cascaded
  into "`return` outside function" and "missing `main`".
- Parse-error recovery that does not cascade.
- "Expected type comes from here" related locations for assignability.
- No info or hint severities exist.

---

## 5. The runtime's own typechecker

Size (measured at `ecfff0c7`; the pin adds `infer/utility_types.rs`, 1,420
lines, `infer/missing_reads.rs` and the bound checks): `typechecker/` is
95,079 lines in 93 `.rs` files.

- `infer/`: 56 files. The largest are `expr.rs` 18,078, `classes.rs`
  5,707, `stmt.rs` 4,249, `generic.rs` 4,176, `predicate_envs.rs` 3,487,
  `narrowing.rs` 2,326, `assignable.rs` 2,298, `diagnostics.rs` 2,245,
  `narrow_scopes.rs` 2,072, `mod.rs` 2,017, `resolve_type.rs` 1,845,
  `literal_freshness.rs` 1,604, `switch_stmt.rs` 1,587, `records.rs` 1,463,
  `signatures.rs` 1,266, `format_definition.rs` 1,124.
- `capture.rs` 2,028; `desugar/` 1,591 (`for_loop`, `for_of`, `do_while`,
  `postfix_incdec`); `type_param_substitution.rs` 2,726; `json_schema.rs` 717;
  `json_strategy.rs` 621.
- `rules/`: 13,939 lines including 3,042 lines of check-discipline tests.

Inference is a single `Inferer` (struct at `infer/mod.rs:885`; the script
phases run at `infer/mod.rs:304-350`) with these phases:
`populate_prelude`, `populate_type_registry`, `populate_imports`,
`signatures`, `infer_global_variables`, `infer_functions`, `infer_classes`,
`collect_exports`, `check_typed`, `shapes::collect`. Type-level and TS-like
diagnostics (assignability, arity, unresolved names, narrowing, excess
properties, literal freshness, variance, generic inference) are emitted
during inference with Submilli wording and no TS codes.

### 5.1 Post-check rules (`typechecker/rules/`; order in `run_rules`, `rules/mod.rs:207-230`)

| Rule (lines) | Checks | Inputs | Severity | TS-equivalent? |
|---|---|---|---|---|
| `missing_return` (563) | function, method, getter or closure falls off the end without a value when its return type excludes `undefined`; getter must return | TypedAst, `TypeDeclarations` (enum exhaustiveness via `control_flow`) | Error | Yes: TS2366 / TS7030 |
| `unreachable` (135) | statement after a block statement that always returns or throws: "unreachable code" | TypedAst, decls | Error | Yes: TS7027 (as with `allowUnreachableCode: false`) |
| `return_outside_function` (121) | top-level `return` ("wrap the body in a function ...") | TypedAst | Error | Yes: TS1108 |
| `fallthrough` (162) | every non-final case body must end with `break`/`return`/`throw`/`continue` | TypedAst, decls | Error | Partly (TS7029 under `noFallthroughCasesInSwitch`; Submilli always errors) |
| `definite_assignment` (182) | non-optional field without an initializer not assigned on all constructor paths | TypedAst | Error | Yes: TS2564 (`strictPropertyInitialization`) |
| `super_call` (258) | subclass constructor calls `super(...)` on every path, before any `return` | TypedAst | Error | Stricter than TS2377 / TS17009 |
| `main_required` (97, scripts only); `main_entry` since 8d397503 (§14.3) | missing `main`, `main` with parameters, duplicate `main`; since 8d397503 also a package that declares `main` (`run_package`) | TypedAst | Error | Submilli-only |
| `doc_consistency` (630) | `@param` names, order and coverage, `@returns` on void or properties, unknown tags | TypedAst + `DocComment`s | Warning | Submilli-only |
| `capability_consistency` (856) | `@capability` tags against `check()` calls of `submilli:security`: literal capability string, binding keys present, extra or missing tags | TypedAst, decls, `check_calls` | Error / Warning | Submilli-only |
| `finalizers` (171, packages; runs first in `check_package`, `rules/mod.rs:163`) | a `finalizer` export has the signature `finalizer(key: string, value: T): void`; `submilli:session#registerFinalizer` is called directly, with a value assignable to `T` | TypedAst, `PD`, resolver | Error | Submilli-only |
| `exported_signature_types` (367, packages) | exported symbol uses a private (non-exported) type, per module and package | `ModuleSymbols`, `PD`, exports | Error | Like TS4xxx declaration-emit privacy errors |
| `exported_docs` (124, packages) | exported symbol or interface member without a doc comment | TypedAst, `PD`, exports | Warning | Submilli-only |
| `check_discipline/` (about 4,900 + tests, packages) | values that reach `check()` must be read once (TOCTOU): re-reads, reads in loops, captures, passing a caller value on after the check, conditional multi-source | TypedAst | Warning | Submilli-only (security) |

After the switch (D-125, upstream SUB-2163): upstream deletes the five
TypeScript rules (`missing_return`, `unreachable`, `return_outside_function`,
`fallthrough`, `definite_assignment`), which this checker reports under
submilli mode's options, and runs the Submilli rules (`super_call` and the
rows marked Submilli-only or like TS4xxx) on the `TypedAst` this compiler
produces. The pin has the public forms over a supplied `TypedAst` and the
declarations alone (7fb0831e, §1.2): `check_script_submilli` and
`check_package_submilli` run only these rules (`run_rules` with
`include_typescript: false`), and read a package's root module from
`TypedAst.package_root_module`.

Shared infrastructure: `body_walk.rs` (378), `control_flow.rs` (312),
`declarations.rs` (860), `check_calls.rs` (480).

Package-only analyses outside `rules/`:

- `compile_capabilities` (225) plus `capability_derivation.rs` (869): derives
  `required_capabilities` and warnings, such as unresolved HTTP host.
- `authority.rs` (3,098): builds `AuthorityMap`, the call graph for security
  review. See `plans/sub-1427-compiler-assisted-review.md`, which removes
  proof statuses and adds `checks`.

Submilli-only diagnostics at inference level include:

- `any` rejected (parser);
- `delete`, `Date`, `WeakMap`, `WeakSet` and `Promise` rejected
  (`infer/expr.rs:1418-1463, 2482`; `resolve_type.rs:511-558`);
- `==`/`!=` against `null`/`undefined` is an error (`language.md:110`);
- mandatory return types on declarations and methods;
- `let x: T;` requires an initializer unless `T` admits `undefined`;
- `main` in a package is an error (`diagnose_package_main_since`);
- unresolved generic `Record` keys;
- tuple index writes ("indexed write on tuple not supported",
  `infer/stmt.rs:2111`);
- `as` to class types not yet supported (`infer/expr.rs:14657`);
- JSON.stringify replacers;
- generic `super.m()`;
- postfix operators on accessors.

---

## 6. Language features: executable versus rejected

Sources: AST and token enums (`ast.rs`, `token.rs`), parser messages, infer
messages, `crates/submilli-shared/llm-prompt.md:111-147`,
`docs/part-6-reference/language.md`, conformance `typescript/EXCLUDED.md`
(at the pin: 3,421 entries, 3,122 "not supported"; 3,478 and 3,207 at
`ecfff0c7`), and probes with
`submilli 0.3.0` (made during the original survey).

**Executable** (has TypedAst and codegen support):

- Values and operators:
  - number, bigint (no `>>>`; no mixing with number), string (UTF-16), boolean,
    null, undefined;
  - regex literals (Rust `regex` engine, compiled size at most 1 MiB);
  - template literals (untagged);
  - all binary operators including `**`, bitwise and shift operators and
    their compound assignments, `in` (narrowing), `instanceof` (classes),
    `??`, value-returning `&&`/`||` with JS truthiness;
  - string `+` with nullable operands, a number or an `Error` (bcfd2d72,
    740c7e05);
  - ternary; optional chaining (field, index, call, method, `!` step);
  - postfix `++`/`--`; `typeof`; `void`; `x!` (runtime checked); `as`
    (runtime-checked structural cast).
- Declarations:
  - `let`/`const`, including several declarators per declaration and comma
    lists in `for` heads (65514466); evolving arrays and uninitialized `let`
    bindings are inferred as tsc does (b70a8ea5);
  - top-level and nested `function` declarations (nested
    become closures); arrow functions and function expressions (non-generic);
  - closures with by-reference capture and per-iteration `let` boxes;
  - default, optional and rest parameters; parameter properties.
- Destructuring:
  - array and object patterns in `let`/`const` and parameters, including
    object rest;
  - array patterns in `for-of`;
  - spread in arrays and objects, including spreads of any iterable into
    arrays (7023e652), and in call arguments (6deaa4a9, SUB-2138: an array
    or tuple into a rest parameter or fixed parameters, through the spread
    tables of §2.1; spec.md:975 still says otherwise); computed
    string keys in object literals; numeric literal property names
    (aa95aef0); object-literal method shorthand.
- Classes:
  - top level only; single `extends` (including generic parents and built-in
    `Error` subclasses); `implements`; fields with `readonly` and `?`;
  - `public`/`private`; instance getters and setters; static methods and
    fields; `super(...)` and `super.m()`; generic classes and methods;
  - nominal `instanceof`; inheritance chain at most 62.
- Types:
  - interfaces (data and methods, optional methods, index signatures keyed
    by `string`, `number` or a template literal with an infinite part);
    number and string enums (not mixed); type aliases including recursive
    ones;
  - `interface`, `type` and `enum` declared in a block, scoped to it
    (cd3cc487);
  - generics, with `extends` bounds on type parameters kept in signatures
    and declarations (8e1bf74f, SUB-2145; `GenericParameters`); unions;
    literal types; template-literal types (aa95aef0); the `object` type
    (62205022); tuples with optional elements; readonly arrays and tuples;
  - `Record<K, V>` (an infinite key domain gives an index signature);
    `keyof T` and `T[K]`, kept as `Type::KeyOf` and `IndexedAccess` over a
    type parameter (57029ce4); the utility types `Partial`, `Required`,
    `Readonly`, `Pick`, `Omit`, `Exclude`, `Extract`, `NonNullable`,
    `Parameters`, `ReturnType`, `NoInfer` and the four string mappings,
    prelude aliases evaluated in Rust (SUB-2142); `typeof` type queries;
    type predicates (`x is T`).
- Control flow:
  - `if`, `while`, `do-while`, `for`;
  - `for-of` over arrays, `Iterator<T>`, `Iterable<T>`, Map and Set;
  - `for…in` (00868ded), lowered by the parser to a `for-of` over
    `held === undefined || held === null ? [] : Object.keys(held)`, the
    object held in a `let` and the key copied to an outer variable when the
    loop names one: no `TypedAst` node;
  - `switch` (no fallthrough; exhaustiveness);
  - unlabeled `break`/`continue`; `return`; `throw` (an `Error` value);
  - `try`/`catch`/`finally`, including Submilli's **multiple typed catch
    clauses** `catch (e: Sub) {} catch (e: Base) {}`.
- Built-ins: Map, Set, Uint8Array, TextEncoder/TextDecoder, Temporal (whose
  `from`, `compare` and `equals` take fields bags, `from` an overflow
  option, f8d3e19a), Math, JSON (as intrinsics), Error classes and
  `MissingValueError` (`error.rs:68`), `RegExp` called without `new`
  (`RegExpConstructor`'s `@call`, 1b4bb4bc), `console.log(...rest:
  unknown[])`, `Object.fromEntries`, `Object.assign` and `Object.groupBy`
  (02581c65). The iterator protocol is Submilli's
  own: prelude `Iterable<T> { iterator(): Iterator<T> }` and `Iterator<T> {
  next(): IteratorResult<T>; close?(): void }`, VTable dispatch
  (`runtime/prelude/iterator/mod.rs:757-835`). There is no `Symbol.iterator`.
- Imports:
  - named, namespace and default imports;
  - `export`, and `export { x } from './m'`;
  - relative module imports inside a package (cycle diagnostics);
  - in a package test file, relative imports of the package's non-entry
    modules (`compile_package_test`);
  - `submilli:*`, `@org/pkg`, `@mcp/<server>` and `@tools`.
  - Calls into stdlib, packages, MCP and tools return synchronously.

**Rejected**, and where:

| Feature | Where | Message |
|---|---|---|
| `async`/`await`, `for await`, `Promise`, `setTimeout` | No token or AST node. The parser reports "`async` functions are not supported" (`parser.rs:4993`), "`await` is not supported" (`parser.rs:5033`) and "`for await` is not supported" (`parser.rs:2723`), each with the help "calls return their value(s) directly" and a rewrite; `Promise` gets "`Promise` is not supported" in types and values (`resolve_type.rs:550`, `infer/expr.rs:1457`); `setTimeout` is an unresolved identifier | Specific + help (except `setTimeout`) |
| Generators (`function*`, `yield`) | Parser: "expected function name"; `yield` is in `STRICT_MODE_RESERVED_WORDS` (`parser.rs:7191`) | Generic |
| `var` | No token; "expected `;` after expression" | Generic |
| Labeled statements | No AST node; "expected `;` after expression" | Generic |
| Prefix `++x` / `--x` | `token.rs:84` ("Postfix-only (no prefix `++x`)"); "expected expression" | Generic |
| Comma operator | `parse_expression` is assignment-level only | Generic |
| Class expressions; classes not at top level | "expected expression"; "a `class` must be declared at the top level of the module" (`parser.rs:815`) | Specific for nested |
| `abstract`, `protected`, static accessors, static blocks, `#private` | `parser.rs:916, 907, 941`; `#` gives "unexpected character `#`" (`lexer.rs:247`) | Specific (except `#`) |
| Getters and setters in object literals; computed methods | "expected `,` or `}`"; `parser.rs:6338` | Partial |
| Generic function expressions or arrows; generic call signatures in interfaces; construct signatures | `parser.rs:5345, 1404, 4540` | Specific |
| `any` | `parser.rs:3677, 3873` | Specific + help |
| `delete` | `infer/expr.rs:2482` | Specific + help |
| `Symbol`, `Proxy`, `Reflect`, `Date`, `WeakMap`, `WeakSet`, `Intl`, other typed arrays | Unresolved identifiers; `Date`/`WeakMap`/`WeakSet` get specific messages (`infer/expr.rs:1418-1451`, `resolve_type.rs:511-540`) | Mixed |
| `namespace`/`module`/`declare`, decorators, overloads (bodiless signatures), `export default`, side-effect imports, default+named imports | `namespace` is reserved (prompt); "expected `;`"; `parser.rs:1792, 1979, 1949`; overloads give "expected `{`" | Mixed |
| Intersection `&`, conditional types, mapped types, `satisfies`, `unique symbol` | Not in `TypeAnnotationKind`; generic parse errors ("expected `:` after index parameter name" for mapped types, `parser.rs:4403`) | Generic |
| Nested destructuring; object destructuring in `for-of`; rest elements in tuple types; empty tuples | `parser.rs:555/676, 2951, 3970, 3961` | Specific |
| Index keys other than `string`, `number` or a template literal with an infinite part (several index signatures in one type are accepted since b13b1727, SUB-2110) | `infer/records.rs:607, 2249-2258` | Specific |
| Sparse arrays `[1, , 3]` | "expected expression" | Generic |
| Tuple index writes; generic namespace functions; `as` to class types | `infer/stmt.rs:2111`, `infer/namespace_symbol.rs:296`, `infer/expr.rs:14657` | Specific |
| Mixed numeric/string enums; `const enum`/`declare enum` | `parser.rs:1663` | Specific |
| `==`/`!=` with null/undefined | Inference (documented `language.md:110`; not reported by 0.3.0) | Specific |

Runtime-only semantics a compiler must respect:

- A read of a missing element or key (an array, tuple, string, `Record` or
  index signature, a match group that did not take part) throws
  `MissingValueError`, unless it reaches a check or a place whose type
  names `undefined` (SUB-2148; row `missing-value`); a write out of range
  keeps `RangeError`. Generic `o[k]` reads and writes go through the record
  path.
- `x!` throws `TypeError`.
- `as` validates the structure at run time.
- Missing values are `undefined`, distinct from `null`.
- JSON undefined handling.
- `main` returns the program result; `console` is a separate stream.

---

## 7. Limits and the no-panic policy

`compiler_limits.rs` (146 lines):

| Constant | Value | Meaning |
|---|---|---|
| `COMPILER_STACK_BYTES` | 128 MiB debug, 16 MiB release | thread stack for any compile or phase API (measured peaks 63 MiB / 2 MiB) |
| `MAX_LIFTED_TYPE_ARGUMENTS` | 1<<16 | type arguments that lifting block-local types adds to their references (`compiler_limits.rs:21`) |
| `MAX_CLOSURE_ARITY` | 255 | closure ABI slots (`checked_closure_arity`) |
| `MAX_TYPE_RESOLUTION_DEPTH` | 256 | nested annotation and alias resolution |
| `MAX_TYPE_NODES` | 1<<16 | nodes in one type |
| `MAX_TYPE_DEPTH` | 512 | depth of one type |
| `MAX_TYPE_WORK` | 1<<24 | per-phase substitution and comparison steps |
| `MAX_INLINE_VALIDATOR_STEPS` | 1<<15 | runtime-check code per cast |
| `MAX_FUNCTION_LOCALS` | 50,000 | Wasm locals per function |
| `MAX_FUNCTION_PARAMS` | 1,000 | Wasm parameters of a function type codegen declares (b13b1727; a host function past it is a codegen `Limit`) |
| `MAX_OPEN_INTERSECTIONS` | 4 | index-value intersections open inside one another (b13b1727, `TypeLimits::enter_intersection`) |
| `MAX_FUNCTION_BODY_BYTES` | 7,654,321 | Wasm body size |
| `MAX_SPREAD_FALLBACK_CHAIN` | 512 | optional-spread override chain |
| `MAX_CLASS_CHAIN_LEN` | 62 | Wasm GC subtype depth at most 63 |
| `MAX_NAMESPACE_DEPTH` / `_NODES` / `_PATH_BYTES` | 128 / 1<<16 / 1 MiB | dependency namespace metadata |

Elsewhere:

- `tree_height.rs`: `MAX_SYNTAX_HEIGHT` 256, `MAX_TYPED_HEIGHT` 1,024
  (measured iteratively).
- `parser.rs:10-13`: `MAX_ERRORS` 20, `MAX_PARSE_DEPTH` 128.
- `lexer.rs:16`: `MAX_LEXER_DIAGNOSTICS` 20.
- `source.rs:23`: `MAX_SOURCE_BYTES` = `u32::MAX - 4`.
- `doc_comment.rs`: per-comment work allowance.
- Engine: about 8.4M expanded locals per module (N13).
- Artifacts: 256 MiB per file, 512 MiB total, 4,096 packages.
- `type_size.rs` (1,222 lines): `TypeTooLarge::{InvalidTemplate,
  InvalidIntersection, Allocation, Nodes, Depth, NamespaceMetadata, Work}`
  (an intersection of fewer than two members is an `Internal` failure, as
  an invalid template is); it counts `KeyOf`, `IndexedAccess`, `Mapped`,
  `Conditional`, `Intersection` and every index signature as other types,
  and `tree_height.rs` counts bound annotations; `substitute_bounds` builds
  under the type budget; `TypeLimits` also bounds method comparisons
  (`compare_methods`) across assignability walks.
- Exceeding a limit gives `CompilerFailure::Limit`, a located error with a
  help line.

No-panic policy (`AGENTS.md:91-150`):

- Production paths (parsing through codegen, module loading, host functions,
  CLI, HTTP, MCP) must report malformed input, unsupported constructs and
  resource limits as diagnostics, typed `Result` errors or runtime traps.
- No `todo!` or `unimplemented!`.
- `expect`, `unreachable!` and asserts are allowed only for documented
  invariants that construction or validation establishes. "Should never
  happen" is not enough.
- Recursion, depth, indexing, arithmetic and allocation sizes need bounds
  enforced before exhaustion.
- Internal failures must never become partial Wasm or guest-catchable traps.
- Poisoned-lock panics are allowed.
- Accepted exceptions are recorded in SUB-633.

Lints (workspace `Cargo.toml:97-123`): `clippy::all = deny` plus 11 readability
lints at deny. `too_many_lines` and `cognitive_complexity` are a tracked
ratchet with thresholds 100 and 25 in `clippy.toml`.

Panic inventory (`plans/sub-633-panic-inventory.md:48-75`):

- N01-N17: 15 fixed on main; N09 (Tokio blocking pool) and N10 (UUID entropy)
  are accepted limitations. N18 (aggregate compiler memory admission, from
  Q03) is open.
- Investigations:
  - Q01: native stack for direct runners. "Fixed on branch".
  - Q02: typed-phase input contract and dependency admission (relevant to an
    external TypedAst producer). "Fixed on branch"; see §2.7.
  - Q03: aggregate token and arena memory. Open as N18.
  - Q04: engine transitions. Open.

The server wraps compiles in `compiler_thread::run`, which turns a panic into
`Panicked`. Fallible allocation (`try_reserve`) is widespread in the compiler.

---

## 8. Drift from `submilli-tsc2/docs/runtime-contract.md` (written at 60f2a857)

This section is history: it was written at `e983a4f3`, and its line numbers
and "HEAD" refer to that commit, not to the pin.

### Code drift, 60f2a857 to e983a4f3

Three commits:

- `f8898da8`: conformance. 390 lines removed from
  `crates/conformance/typescript/unexplained.txt` (now empty); reasons moved
  into about 60 `.triage` files. This matters because the prior doc says the
  tsc2 harness shares this suite.
- `781c6aa6` (SUB-1668): `runtime/prelude/string/{gc_text.rs (new), install.rs,
  mod.rs, transforms.rs}` and tests. Runtime-only.
- `e983a4f3`: `submilli-wasm` 0.1.11 to 0.1.12; plan documents.

No file under `typed_ast.rs`, `types.rs`, `package_declaration.rs`,
`compile*.rs`, `diagnostics.rs`, `typechecker/`, `codegen/`, `parser.rs` or
`span.rs` changed. Every line reference in runtime-contract.md that I checked
still resolves:

- `compile.rs:102, 306`; `infer/mod.rs:64, 306`; `rules/mod.rs:30-74`;
  `capture.rs:18`; `desugar/mod.rs:212`; `source.rs:104, 203`; `span.rs:81`;
  `diagnostics.rs:5-17`; `doc_comment.rs:14-24`; `types.rs:285-424`.
- Two are off by about 3 lines: `front_end_with_transitive` is now
  `compile.rs:182-227`, and root-export production is `infer/mod.rs:618-622`.

### Inaccuracies or omissions in runtime-contract.md (true at both commits)

1. **Pipeline.** The doc lists infer, check, capture, desugar, codegen. For
   packages, the rules run inside `infer_package_checked`, and two more
   TypedAst consumers run before capture:
   `compile_capabilities::derive_package_requirements` and
   `authority::analyse` (`compile.rs:642-667`). Both are `pub(crate)`, and
   `check_package` is `pub(in typechecker)`. An external front end cannot
   drive the package path through public API without an upstream change.
   Script compilation can be driven through public API: `check_script`,
   `capture`, `desugar`, `codegen_with_type_info`.
2. **Outputs.** The doc never states the artifact. Compilation ends in Wasm
   bytes plus `TypeInfoTable`. `CompiledPackage` also carries
   `required_capabilities` and `authority_map`. `TypedAst` is not serde.
3. **Host and internal packages.**
   - Host packages are `submilli:number` and `submilli:temporal`; the doc lists
     only number.
   - Internal packages are `submilli:json` and `submilli:mcp`.
   - `__submilli_internal` is a Wasm import-module name
     (`runtime/host.rs:25`), not a declaration package.
4. **Reserved FileIds.** The list omits `FileId::COMPILER = u32::MAX-24`
   (`FIRST_RESERVED`), used for spanless fatal diagnostics.
5. **Limits.** The list omits `COMPILER_STACK_BYTES`,
   `MAX_INLINE_VALIDATOR_STEPS`, `MAX_FUNCTION_BODY_BYTES`,
   `MAX_SPREAD_FALLBACK_CHAIN`, `MAX_NAMESPACE_NODES`,
   `MAX_NAMESPACE_PATH_BYTES`, and the parser/lexer caps (`MAX_PARSE_DEPTH`
   128, `MAX_ERRORS` 20, `MAX_LEXER_DIAGNOSTICS` 20).
6. **Side tables.** Missing from the doc's list: `runtime_source_types`,
   `runtime_chain_types`, `runtime_class_fields/parameters/contexts`,
   `closure_names`, `nested_function_names`, `placeholder_closures`,
   `authored_parameter_types`.
7. **`TypeKind::Class`.** Also carries `generics`, `narrowing_checks`,
   `constructor_visibility`, `static_visibility` and `static_fields`.
   `Param.optional` and `MethodSig.optional` exist. `DefaultValue` includes
   `OmittedNumber`, `EmptyObject`, `GlobalConst` and `EnumVariant`.
8. **`new` and template lowering.** Not stated in the doc: `new C()` is
   `Call{<C>#constructor}`, and templates use `IntrinsicCall(ToString)`.
9. **Diagnostic.** Still has no `code` field at HEAD. The server's JSON
   payload drops `help`.
10. **Engine.** `submilli-wasm` is now 0.1.12 (it was 0.1.11). The INT-001
    pin `60f2a85761ce` can move to `e983a4f3` with no compiler-facing change;
    only the conformance triage files differ.
11. **Submilli-only syntax.** Multiple typed `catch` clauses, and the
    `Iterable`/`Iterator` protocol without `Symbol`, are not mentioned. A
    TS-derived front end must accept both.

---

## 9. Implications for a ts-go-derived compiler

- The output contract per script is an error-free `TypedAst` built with
  `TypedAst::with_package("main")` and `try_push_*`, together with warnings
  as `Vec<Diagnostic>`.
- The output per package is `TypedAst` + `PackageDeclaration`:
  - `values`/`types` from the root module only;
  - `runtime_types` from all modules, statics stripped;
  - `runtime_generics`; refreshed `shapes`; `exports`;
  - `internal_modules` for non-entry modules, `finalizer_argument` for a
    valid `finalizer` export (since INT-151 a build for tests adds to the
    entry of a module the load does not evaluate the `let` of
    the function that evaluates it, `mod:<package>#<module>#<evaluate>`, which
    the test's tree calls;
    upstream's front end writes none, D-1128);
  - `runtime_functions`/`runtime_globals`/`closure_caches` left for codegen.
- The package path is drivable through public API since 7fb0831e: the
  rules over a supplied `TypedAst` (`check_package`,
  `check_package_submilli`), capability derivation
  (`compile_capabilities::derive_package_requirements`) and authority
  analysis (`authority::analyse`); `package_root_module` names the root
  module. `typecheck_package_to_typed_ast` exists for inspection only.
- Inputs are prelude, host and stdlib `PackageDeclaration`s rather than
  `lib.d.ts`. The global scope must come from the prelude declaration
  (`Dispatch` per interface, `intrinsic` properties, namespaces), and
  dependency declarations must pass `check_type_limits`. This compiler
  renders them as declaration source with a side table back to their
  entries (INT-002, D-104, D-105). Upstream's inference takes the prelude
  from the caller's packages (`populate_prelude`, `infer/imports.rs:87`);
  only `compile.rs` adds the runtime's own. Some of the prelude's types are
  upstream's checker's rather than its declaration's (`Array#flat`'s
  result, the callback-predicate narrowing of `filter`/`find`/`findLast`,
  `Set#intersection`, `JSON`, `assert`, iteration of `Iterator<T>`), and
  `ReadonlyMap`/`ReadonlySet` are aliases of `readonly Map`/`readonly Set`,
  which TypeScript cannot write. The utility types are prelude aliases
  whose bodies apply themselves, which upstream evaluates in Rust; this
  compiler writes TypeScript's own text in their place (D-111, D-127).
  Bounds come from `GenericParameters`; an index read of a match array is
  `string` (the missing group a run-time `MissingValueError`).
- The TypedAst must not contain general intersection, conditional or mapped
  types, or `any`. Template-literal types (`Type::TemplateLiteral`),
  `object` (`Type::NonPrimitive`), and over a type parameter `keyof T`
  (`KeyOf`), `T[K]` (`IndexedAccess`) and the utility types (`AliasRef` to
  the prelude's) are representable (CD-004 covers the rest). Every construct in
  section 6 that the runtime cannot run must be rejected with a diagnostic.
- Codegen trusts the tree: the phase input contract accepts only
  compiler-produced trees (Q02, §2.7). Shape errors surface as `Internal`
  failures, so the new compiler must meet every pre-resolution item in
  section 2.6.
- Diagnostics must project onto `Diagnostic{severity, span, message, help,
  notes}`. Adding a `code` field needs an upstream change, and so does
  carrying `help` in server JSON.

## 10. Drift, e983a4f3 to ecfff0c7 (surveyed 2026-11-07)

`e983a4f3` (2026-10-13) is an ancestor of `ecfff0c7` (2026-11-07, "SUB-2132:
Type whole regex matches as string (#351)", upstream main). The range holds
142 commits and no merge commits. 66 of them touch `crates/interpreter/src`,
and 33 touch the core contract files (`typed_ast.rs`, `types.rs`,
`package_declaration.rs`, `compile.rs`, `lib.rs`, `span.rs`, `mangle.rs`,
`compiler_limits.rs`, `type_size.rs`, `ast.rs`, `package_config.rs`,
`typechecker/infer/mod.rs`, `typechecker/rules/mod.rs`). The workspace version
moved from 0.4.0 to 0.6.1. `submilli-wasm` stays at 0.1.12 and `wasm-encoder`
at 0.248.

Method: the checkout was read only with `git diff/log/show/grep`. I ran
`git diff e983a4f3 ecfff0c7` on every file sections 1 to 7 cite. I attributed
each change with `git log -S<token> e983a4f3..ecfff0c7 -- <file>`. Line
numbers come from `git show ecfff0c7:<path>`. Paths are under
`crates/interpreter/src/` unless they name another crate.

These files did not change: `diagnostics.rs`, `compiler_error.rs`,
`shape.rs`, `type_info.rs`, `doc_comment.rs`, `rendering.rs`,
`did_you_mean.rs`, `namespace_symbol.rs`, `arena.rs`, `lexer.rs` and
`compile_capabilities.rs`. So `Diagnostic`, `Severity`, `CompileError`,
`CompilerFailure`, `CompilerStage`, `Shape`'s definition, `TypeInfoTable` and
`DocComment` keep their shapes. The 12 diagnostic snapshots in §4.4 are
byte-identical.

### 10.1 API entry points (`compile.rs`, `lib.rs`, `typechecker/`)

- **Added `typecheck_package_to_typed_ast(package_name, root_module:
  ModulePath, modules: &[PackageSourceModule]) -> (TypedAst,
  Vec<Diagnostic>)`** (`compile.rs:370`, re-exported in `lib.rs`). It is the
  package counterpart of `typecheck_to_typed_ast`. It parses every module
  past syntax errors and lowers recovered modules (`lower_recovered_module`).
  Its inference uses stdlib, prelude and host as externals with no
  transitive set. A module's `FileId` is its index in `modules`. Conformance
  uses it (`crates/conformance/tests/support/case_errors.rs:192`).
  - Commits: 704196e6 "Conformance: run multi-file TypeScript cases (#209)",
    which added it; cd3cc487 "SUB-2093: Block-scoped interfaces, type aliases
    and enums (#337)", which added past-error lowering.
- **Added `compile_package_configured(stdlib: Stdlib, package_name,
  root_module, modules, dependencies, transitive, config: &BTreeMap<String,
  String>, surface: PackageSurface) -> Result<CompiledPackage,
  CompileError>`** (`compile.rs:854`).
  - It is public under `compile::` only, not re-exported at the crate root.
  - A module whose path is `config` is parsed through
    `package_config::resolved_tokens`, with overrides substituted
    (`parse_config_module`, `compile.rs:1113`).
  - Without a `config` module, `config` must be empty
    (`package_config::resolve(&[], config, ..)`).
  - `compile_package_with_transitive_checked_for` (`compile.rs:832`) now
    delegates to it with an empty config and `PackageSurface::Public`.
  - Caller: `crates/submilli-build/src/driver.rs:229`.
  - Commit: 149ac2d5 "Add install-time package configuration (#256)".
- **Added `PackageSurface::{Public, WithTestModules}`** (`compile.rs:268`)
  **and `PackageTestSurface { modules: BTreeMap<ModulePath,
  InternalModuleExports> }`** (`compile.rs:286`). Both are re-exported in
  `lib.rs`. Commit: 41fc3666 "SUB-1236: Let package tests import their
  package's internal modules (#284)".
- **Added `compile_package_test_checked(owner: &PD, surface:
  &PackageTestSurface, importer: &ModulePath, source, filename, file,
  packages: &[&PD]) -> Result<CompiledScript, CompileError>`**
  (`compile.rs:530`) and its adapter `compile_package_test(...) ->
  Result<CompiledScript, Vec<Diagnostic>>` (`compile.rs:1195`). Only the
  adapter is re-exported at the root.
  - A test file may import the package's non-entry modules by relative path
    (`../src/paths`).
  - Codegen links against an owner declaration widened with the internal
    exports under their mangled names (`test_codegen_owner`).
  - `submilli build` now calls the adapter for tests
    (`crates/submilli/src/commands/build.rs:1073`) instead of
    `compile_script_owned_by`.
  - Commit: 41fc3666.
- **`CompiledPackage` gains `test_surface: Option<PackageTestSurface>`**
  (`compile.rs:263`). It is `Some` only for `WithTestModules`. Commit:
  41fc3666.
- **`ScriptImports` gains `tools: bool`** (`compile.rs:43`), set when a
  script imports `@tools` (`runtime::TOOLS_PACKAGE`,
  `runtime/tools.rs:36`). Commit: c6f81975 "SUB-1694: Let programs call the
  application's tools over the HTTP API (#216)".
- **Added `ParsedScript::external_imports_with_stdlib(&self, stdlib: &[PD])
  -> Result<ScriptImports, CompileError>`** (`compile.rs:63`).
  `external_imports()` (`compile.rs:57`) now delegates to it. Commit:
  9ee685e1 "SUB-209: Suggest missing imports from all available packages
  (#349)".
- **Script front end**: `front_end_with_transitive` (`compile.rs:196-245`)
  now calls `infer_with_transitive_for_owner_checked(owning_package, ...,
  test_modules)` (`typechecker/infer/mod.rs:116`). That function is
  `pub(crate)`, not public API.
  - The public `infer_with_transitive_checked` (`infer/mod.rs:94`) keeps its
    signature and passes `None, None`.
  - The owner decides whether a dependency's reserved `finalizer` export is
    visible: others get `PD::without_finalizer()`, see §9.4.
  - Commits: 18936ddf "SUB-1860: Add durable package finalizers (#254)" and
    41fc3666.
- **Unchanged signatures, moved lines.** In `compile.rs`: `parse_script`
  102→116, `typecheck_checked` 256→301, `typecheck_parsed_checked`
  270→315, `typecheck_to_typed_ast` 306→351, `compile_script_checked`
  329→483, `compile_script_owned_by_checked` 345→499,
  `compile_parsed_script_timed_checked` 367→643,
  `compile_parsed_script_with_transitive_checked` 388→664,
  `compile_package_checked` 504→793,
  `compile_package_with_transitive_checked` 524→813,
  `compile_package_with_transitive_checked_for` 543→832. The adapters are
  now at 1165-1265.
- **Package inference**: `infer_package_checked` (`infer/mod.rs:364`, was
  306) keeps its signature. It now:
  - strips `finalizer` from every external package
    (`infer/mod.rs:377-380`);
  - records the root module's finalizer argument check
    (`record_finalizer_argument`, `infer/mod.rs:696`);
  - fills `TypedAst.internal_modules` for non-entry modules
    (`infer/mod.rs:699-702`).
  - Commits: 18936ddf, 8dda2dd8 "SUB-1930: Add an engine finalizer API and
    move hosts to it (#293)", 41fc3666.
- **AST precondition (affects CD-001).** Inference now also runs
  `validate_lowered_local_types` (`infer/mod.rs:1426`). An `Ast` that
  declares an `interface`, `type` or `enum` inside a block and has
  `Ast.lowered_local_types == None` is rejected as
  `CompilerFailure::Internal` ("a type declared in a block was not lifted to
  module scope").
  - `lower_patterns` now runs the new `lower_local_types` pass
    (`lower_patterns.rs:30`).
  - `lower_local_types` is `pub(crate)`. A caller building its own `Ast`
    can reach it only through `lower_patterns::lower_patterns`.
  - Commit: cd3cc487.
- **Rules API**: `rules::check` (`rules/mod.rs:31`), `check_script` (41) and
  `capability_binding_type` (62) are unchanged. `check_package` (83) is
  still `pub(in crate::typechecker)` and now runs the new
  `finalizers::run` first (`rules/mod.rs:93`). `run_rules` is at 122-141.
  Commits: 18936ddf and 8dda2dd8.
- **Phase APIs, unchanged signatures**:
  - `capture` (`typechecker/capture.rs:20`) and `desugar`
    (`typechecker/desugar/mod.rs:214`).
  - In `codegen/mod.rs`: `codegen` (703), `codegen_owned_by` (720),
    `GeneratedModule` (740-746), `codegen_with_type_info` (748),
    `codegen_package_with_type_info` (766).
  - `infer` (`infer/mod.rs:69`), `infer_with_transitive` (78),
    `infer_package` (339).
- **New public modules** in `lib.rs:16-47`:
  - `package_config` (149ac2d5); see §9.6.
  - `property_keys` (aa95aef0 "Support record key domains and numeric
    string indexing (#338)"): property-name domains for index signatures
    and template types. Public fns: `matches_name`, `canonical_number`,
    `matches_units`, `pattern`, `runtime_domain`, `normalize_template`.
  - `import_suggestions` (9ee685e1): `ImportSuggestions`.
  - `doc_directives` and `docs_view` (9ef0a965 "SUB-1399: Scope agent
    documentation to the blueprint ... (#281)"): documentation tooling,
    outside the compile path.
  - `pub(crate) lower_local_types` (cd3cc487).
  - New root re-exports: `LoweredLocalTypes`, `PackageSurface`,
    `PackageTestSurface`, `compile_package_test`,
    `typecheck_package_to_typed_ast`, `VirtualDispatch`,
    `FinalizerArgumentCheck` and `InternalModuleExports`.
- **Declaration providers.** `stdlib/mod.rs` now defines
  `stdlib_package_declarations` at line 193; the core list is at 201-217.
  `runtime/host.rs` re-exports it at 2005.
  - The core stdlib gains `submilli:variables` (`stdlib/variables.rs`, one
    function `get`, with `FileId::VARIABLES`). Commit: 576bc41a "SUB-1863:
    Add package configuration variables and aliases (#253)".
  - The internal host declarations (`runtime/host.rs:1996-2003`) gain
    `submilli:tools` (`runtime/tools.rs:216`, `tools_call_package_declaration`;
    c6f81975).
  - They also gain a second declaration named `submilli:number`
    (`number_coercion_definitions`, `host.rs:2036`, `toNumber(string)`;
    0eb34955 "SUB-2102, SUB-1830, SUB-2106: Number, String and prelude gaps
    vs tsc (#340)"). Uncertain: what a duplicate `package_name` across the
    host and internal lists means for consumers.
  - Host declarations are unchanged at `host.rs:1988`, and
    `cached_runtime_package_declarations` is still at
    `runtime/prelude/declaration.rs:206`.
- **Execution APIs.** Line moves:
  - In `runtime/mod.rs`: `LinkedPackageModule` 306,
    `StoreData::install_type_info` 389, `install_package_modules_async`
    419, `RuntimeConfig::native_stack_size` 562, `engine` 568,
    `wasmtime_config` 579, `store_async` 631, `run` 660, `run_compiled` 671.
  - In `runtime/exec.rs`: `instantiate_program_async` 21 and
    `dispatch_main_async` 35.
  - New public items:
    - `runtime::{FinalizerCall, FinalizerError, invoke_finalizer_async}`
      (`runtime/finalizers.rs:15, 23, 81`; 8dda2dd8).
    - New `runtime` submodules `approvals`, `durable`, `effects`,
      `filesystem`, `default_filesystem`, `model_calls`,
      `session_finalizers` and `tools`.
  - `StoreData` gains public fields (`filesystem`, `effects`, `variables`,
    `tool_provider`, `approval_provider`, `session_finalizers`,
    `finalizing`, ...). `StoreData::with_vfs` and `with_vfs_and_cap` now
    take a leading `RunId`.
  - These are runtime-side, not compiler contract. They are listed because
    §1.2 enumerates execution APIs.

### 10.2 TypedAst nodes and side tables (`typed_ast.rs`, 1,736 → 1,827 lines)

- **Renamed and retyped `TypedExprKind::McpCall { server: String, tool,
  args }` → `VirtualCall { target: VirtualDispatch, tool: String, args }`**
  (`typed_ast.rs:96-100`). It covers `@mcp/<server>` and `@tools`.
  Semantics changed too: a known-return call is now wrapped in an ordinary
  `Cast` by the typechecker. Before, the containing expression's type drove
  JSON materialization. Commit: c6f81975.
- **`TypedExprKind::GenericMethodCall` gains `type_args: Vec<Type>`**
  (`typed_ast.rs:145-160`, field at ~152). It holds the method's own type
  arguments for a runtime-generic host method (`Response#json<T>`), passed
  as a trailing `$types` environment. It is empty for every other method.
  Commit: 30c8d9db "SUB-2086, SUB-363, SUB-2084: One checked-call table and
  a host-checked Response#json<T> (#333)". Uncertain: how a declaration
  marks a host method as runtime-generic. `package_declaration.rs` was not
  touched by that commit.
- **Added `Intrinsic::ToObject`** (`typed_ast.rs:577`): a `{}` value flowing
  into an object type. Params `(value: unknown)`, returns `unknown`, display
  name `Object`. Commit: f2ea9a78 "Fix a compiler crash, traps and Node
  differences (traps round two) (#227)".
- **Retyped `TypedStmtKind::For.init: Option<StmtId>` → `Vec<StmtId>`**
  (`typed_ast.rs:694`). The `for` head now holds one statement per
  declarator. Pre-desugar only. Commit: 65514466 "Declare several variables
  in one `let` or `const` (SUB-1897) (#310)".
- **Added `TypedChainPart::span(&self) -> Span`** (`typed_ast.rs:375`), a
  method. Commit: 9797df3e "Equality narrows optional chains, enum members
  and tuple discriminants as tsc does (#280)".
- **New `TypedAst` fields** (struct now `typed_ast.rs:911-1013`, was
  863-944):
  - `postfix_operand_types: BTreeMap<(u32,u32,u32), Type>` (931): the
    narrowed type a binding's postfix `++`/`--` reads, keyed by the name's
    span. Commit: 9dd72ab1 "Function types and calls agree with tsc: void
    arguments, union calls, optional method overrides (9 issues) (#231)".
  - `inherited_static_receivers: BTreeMap<ExprId, MangledName>` (952):
    static member reads or calls named through a subclass that inherits
    them (`Sub.hello()`), with that subclass. Commit: f2ea9a78.
  - `unparsed_main: bool` (971): mirrors `Ast::unparsed_main`, a `main` that
    did not parse. Commit: 48b04dc8 "Fix main, async and for await cascades;
    name re-exports in docs (#287)".
    This compiler (INT-026, D-235) sets it for a `main` its lowering
    leaves out with the error reported (a `this` parameter, a
    signature outside the subset): its front end builds the tree from the
    parse in one step, and the field's one reader, `main_required`, reads
    it as upstream's parser means it, "a `main` was declared, is not in
    the tree, and its error is reported", so no missing-`main` cascade.
  - `internal_modules: BTreeMap<ModulePath, InternalModuleExports>` (995):
    filled by package inference, taken by `compile_package_sources` before
    capture (`compile.rs:960`). Commit: 41fc3666.
  - `test_exports: Vec<ExportEntry>` (999): extra Wasm exports of a
    `WithTestModules` build. Commit: 41fc3666.
  - `finalizer_argument: Option<FinalizerArgumentCheck>` (1003): the check
    codegen emits in the hidden export that restores the finalizer argument.
    Commit: 8dda2dd8.
- **New types**:
  - `FinalizerArgumentCheck { target: Type, check: Type }`
    (`typed_ast.rs:1018-1021`; 8dda2dd8).
  - `InternalModuleExports { values: BTreeMap<String, ValueSymbol>, types:
    BTreeMap<String, TypeSymbol>, unexported: BTreeSet<String> }`
    (`typed_ast.rs:1031-1037`; 41fc3666).
- **`TypedClassField` gains `method_signature: bool`** (`typed_ast.rs:1192`):
  a bodyless optional method `f?(): T;` emits nothing. Commit: 9dd72ab1.
- **`InterfaceCarrier` gains `RegExpMatchArray`** (`typed_ast.rs:1299`).
  This is serialized, because it rides in `FieldNarrowingCheck` inside
  `PackageDeclaration`. Commit: e658b3e8 "SUB-2074: Reduce wasted turns in
  agent-written programs (#321)".
- **Phase input contract documented** on `TypedAst`
  (`typed_ast.rs:885-910`).
  - Public phase APIs accept only compiler-produced trees at the right
    stage. Hand-built trees are not supported inputs.
  - Every embedded `Type` must stay within `MAX_TYPE_DEPTH` and
    `MAX_TYPE_NODES`.
  - Phase work and destruction must run on a `COMPILER_STACK_BYTES` stack.
  - This resolves Q02 (`plans/sub-633-panic-inventory.md:73, 759-...`,
    "Fixed on branch").
  - Commit: c693b06f "Document runtime stack and typed-phase contracts
    (Q01, Q02, N18) (#210)".
- **Counts**: `TypedExprKind` still has 43 variants (`typed_ast.rs:15-271`)
  and `TypedStmtKind` 21 (`typed_ast.rs:652-785`).
  `runtime_type_is_testable` is `pub(crate)` at `typed_ast.rs:1325`; its
  body `runtime_type_is_testable_inner` is at 1337-1373.
- **Mangling (content)**:
  - Block-local types are lifted to module scope under the key
    `<Name>%<block start>`. When outer type parameters are lifted, the key
    becomes `<Name>%<block start>%<lifted count>` and references pass them
    explicitly (`Box%12%1<T>`). The key is therefore part of the type's
    mangled name (`lower_local_types.rs:1-22, 34-40, 715, 1089`). Commit:
    cd3cc487.
  - New `mangle::finalizer_argument(pkg)` = `pkg#finalizer:argument`
    (`mangle.rs:44`), the hidden export (8dda2dd8).
  - New `mangle::property_setter(p)` = `@set:<p>` (`mangle.rs:79`). Codegen
    lowers `recv.p = v` on a prelude interface to a call of
    `<iface>#@set:<p>` when the prelude declares one. Commit: 697cd135
    "Bring the prelude in line with TypeScript's built-ins (#252)".
- **Input `Ast` (CD-001 replaces it, listed for completeness)**:
  - `StmtKind::For.init: Vec<StmtId>` (65514466).
  - `TypeAnnotationKind::TemplateLiteral { parts, substitutions }`
    (`ast.rs:792`; aa95aef0).
  - `IndexSignatureAnnotation.key: TypeAnnotation` (`ast.rs:1154-1159`;
    aa95aef0).
  - A class member `method_signature` flag (9dd72ab1).
  - A pattern `defaulted` flag and `Ast` pattern side tables
    `tuple_pattern_pad_defaults`, `object_pattern_pad_defaults`,
    `object_pattern_sources`, `tuple_pattern_defaults` and
    `const_pattern_sources` (8f2ed8f1 "Destructuring agrees with tsc ...
    (#226)" and a3b25424).
  - `Ast.unparsed_main` (48b04dc8).
  - `Ast.lowered_local_types: Option<LoweredLocalTypes { diagnostics,
    scopes, .. }>` (cd3cc487).
  - New methods `exprs_within` and `try_peel_parens`.

### 10.3 `Type` (`types.rs`, 2,039 → 2,255 lines)

- **Added variant `Type::TemplateLiteral { parts: Vec<String>, substitutions:
  Vec<Type> }`** (`types.rs:308-311`).
  - `primitive_behavior` is `String` (966).
  - `is_string_shaped` (1052) and `contains_string` (1066) accept it.
  - Construction normalizes it through `property_keys::normalize_template`:
    literal holes collapse and union holes distribute.
  - Allowed holes: string, number, bigint, boolean, null, undefined, type
    parameters, never, and nested templates or unions of these
    (`typechecker/infer/resolve_type.rs`, `valid_template_hole`).
  - `type_size` gains `TypeTooLarge::InvalidTemplate` (`type_size.rs:25`)
    for a template with inconsistent parts and substitutions.
  - Serialized as `{"TemplateLiteral":{"parts":[...],"substitutions":[...]}}`.
  - Commit: aa95aef0.
- **Added variant `Type::NonPrimitive`** (`types.rs:443`): TypeScript's
  `object`. It has `{}`'s members and lowers as `unknown`. Method dispatch
  routes it to prelude `Object` (`types.rs:~1266`). Serialized as
  `"NonPrimitive"`. Commit: 62205022 "The `object` type and small fixes to
  match tsc (#251)".
- **Retyped `IndexSignature`** (`types.rs:185-192`): it is now
  `{ string_keyof_includes_number: bool, key: Box<Type>, value: Box<Type>,
  readonly: bool }`. Both new fields are `#[serde(default)]`: `key`
  defaults to `Type::String`, the flag to `false`.
  - `key` is the key domain: `string`, `number`, a template literal with an
    infinite part, or a union of these (`infer/records.rs:1351-1360`,
    `valid_index_domain`).
  - A `Record<K, V>` with an infinite key domain produces an index
    signature with that key. Finite keys still become fields
    (`records.rs:80-120`).
  - An annotated index signature sets `string_keyof_includes_number:
    true` (`records.rs:122-137`), so `keyof` gives `string | number` as in
    TypeScript.
  - `map_value`/`try_map_value` were renamed `map_types`/`try_map_types`
    and now also map `key` (`types.rs:199, 209`).
  - Commit: aa95aef0.
- **New public `Type` helpers**:
  - b95481fd "Match tsc on `{}`, type-parameter narrowing and
    likely-mistake errors (#214)": `holds_every_value` (712),
    `refinement_pieces` (731), `refines_type_parameter` (753),
    `any_object` (769), `empty_object` (782), `is_empty_object` (793),
    `lowered` (806), and the free fn `without_members_of_empty_object`
    (1404).
  - `is_regexp_match_array` (451) and `regexp_element` (457).
  - `holds_no_element` (857).
  - `pub(crate) primitive_union_members` (51acfe99 "SUB-2075: Narrow host
    fields and call primitive union methods (#323)").
  - Semantic point: `{}` and `object` "lower as `unknown`". Codegen now
    matches on `Type::lowered()` instead of `peel()`, so `{}` is no longer
    an empty object struct at run time (b95481fd).
- **Union canonicalization changed** (`Type::union`, `types.rs:~1165-1180`;
  b95481fd and 62205022):
  - `T | (T & {})` drops the refinement.
  - `object | {}` drops `object`.
  - `widen_literal` on a union drops members that `{}` already holds
    (`without_members_of_empty_object`).
  - This changes the canonical `Type` (and so `Shape` dedup and mangled
    displays) for programs that use `{}`.
- **Comment only**: `ObjectField.method` now says both kinds compare
  contravariantly (a8c216e7 "Compare method parameters contravariantly
  (SUB-1720, SUB-1532) (#270)"). That is a checker behavior change, not a
  shape change.
- **Count and range**: the enum is now `types.rs:297-444` (was 285-424). It
  has two more variants: §2.4's count of 30 becomes 32. A mechanical count
  of top-level variant lines gives 29 → 31, so the §2.4 count may be off by
  one.

### 10.4 PackageDeclaration (`package_declaration.rs`, 1,403 → 1,464 lines)

- **Removed field `mcp_server: Option<String>`; added `virtual_dispatch:
  Option<VirtualDispatch>`** (`package_declaration.rs:64`).
  - It is `#[serde(default, skip_serializing_if = "Option::is_none")]`.
  - New enum `VirtualDispatch::{Mcp { server: String }, Tools}`
    (`package_declaration.rs:17-22`) with `package_name()` (`@mcp/<server>`
    or `@tools`) and `host_module()` (`submilli:mcp` or `submilli:tools`).
  - JSON: the `mcp_server` key is gone, and `virtual_dispatch` serializes
    externally tagged (`{"Mcp":{"server":"x"}}` or `"Tools"`).
  - The MCP catalog sets it at `crates/submilli-shared/src/mcp/catalog.rs:88`,
    and application tools use `VirtualDispatch::Tools` (catalog.rs:634).
  - Commit: c6f81975.
- **Added `DefaultValue::OmittedString(String)`**
  (`package_declaration.rs:819`): replaces only an omitted argument, not an
  explicit `undefined` (`String()` is `""`). New method
  `DefaultValue::replaces_undefined()` (844). Serialized variant. Commit:
  0eb34955.
- **`FieldSig` gains `method: bool`** (`package_declaration.rs:1068`): a
  bodyless optional method that a subclass may override with a method. It
  is `#[serde(default, skip_serializing_if = Not::not)]`. Commit: 9dd72ab1.
- **`IndexSignature` key (from §9.3)** is serialized inside
  `TypeKind::Interface.index` (`package_declaration.rs:902`),
  `Type::Object.index` and `Shape::Object`. The JSON now always carries
  `string_keyof_includes_number` and `key`.
- **`InterfaceCarrier::RegExpMatchArray`** can appear in
  `FieldNarrowingCheck` (`package_declaration.rs:477`; e658b3e8). Artifact
  schema note "v15".
- **`Type::TemplateLiteral` and `Type::NonPrimitive`** can appear anywhere
  a `Type` is serialized. The shape collector recurses into template
  substitutions (`package_declaration.rs:619-623`; aa95aef0 and 62205022).
- **Reserved export `finalizer`.** New `pub(crate) PD::without_finalizer()`
  (`package_declaration.rs:107`; 18936ddf).
  - A package may export `finalizer(key: string, value: T): void`, and the
    new package rule `rules/finalizers.rs` validates the signature.
  - The rule also requires `submilli:session#registerFinalizer` to be
    called directly, with a value assignable to `T`.
  - The finalizer stays in the package's own `values`. It is removed from
    the view of every other consumer (`infer/mod.rs:140-147, 377-380`).
  - Codegen additionally exports `pkg#finalizer:argument`, the argument
    check (8dda2dd8; artifact schema v12).
- **Unchanged**: `TypeKind` and its variants, `ValueKind`, `Param`,
  `MethodSig`, `PropertySig`, `Dispatch`, `ClassExtends`, `AccessorSig` and
  `NamespaceSymbol`. `TypeKind::Interface` still has no `extends` (comment
  "no `extends` in v1", `package_declaration.rs:894`).
- **Line moves**: struct 21-54 → 49-84, `from_typed_ast` 76 → 113,
  `refresh_shapes` → 192, `check_type_limits` 177 → 214, `DefaultValue`
  804-838, `TypeKind` 836 → 893.
- **Artifact**: `ARTIFACT_SCHEMA_VERSION` 11 → 16
  (`crates/submilli-build/src/artifact.rs:42`). Annotated steps:
  - v12: the finalizer argument export.
  - v15: `RegExpMatchArray` narrowing metadata.
  - The release skill now bumps the version on every runtime release
    (`artifact.rs:32-41`).
  - The file set is unchanged (`artifact.rs:44-50`).
  - `ArtifactMetadata` gains `config: PackageConfig` (149ac2d5).
  - `Artifact` gains `fingerprint: [u8; 32]` (31eb71d4 "SUB-2040: Recompile
    installed packages when the compiler changes (#304)").

### 10.5 Diagnostics, errors and failures

- `Diagnostic`, `Severity`, `CompileError`, `CompilerFailure` and
  `CompilerStage` are unchanged (their files have no diff).
- **`FileId` reserved range** (`span.rs:17, 43`; 576bc41a):
  - `FIRST_RESERVED` and `COMPILER` move from `u32::MAX-24` to
    `u32::MAX-25`.
  - New `FileId::VARIABLES = u32::MAX-24`, displayed as
    `submilli:variables`.
  - `SKILLS` stays `u32::MAX-23`.
- New `CompilerFailure::Internal` producers:
  - an unlifted block-local type (`infer/mod.rs:1426-1442`);
  - the finalizer rule's propagated type-budget exhaustion.
- New limit `MAX_LIFTED_TYPE_ARGUMENTS = 1<<16`
  (`compiler_limits.rs:21`; cd3cc487).
- `TypeTooLarge::InvalidTemplate` (`type_size.rs:25`; aa95aef0). Its display
  text is "template type has inconsistent parts and substitutions".
- Server JSON: `ExecuteError`, `DiagnosticPayload` and `DiagnosticNote`
  moved to `crates/submilli-server/src/domain/execution_error.rs:3-60`.
  `submilli-server/src/error.rs` now only re-exports them; it also adds
  `DenialDetails`.
  - `DiagnosticPayload.severity` is now `String`, which serializes the same.
  - It still drops `help`, end positions and codes.
  - Commit: 08c82029 "SUB-1842: Recover durable runs after server restart
    (#279)".
- New diagnostic-producing modules: `typechecker/infer/likely_mistakes.rs`
  (b95481fd), `import_suggestions.rs` (9ee685e1, "suggest missing imports
  from all available packages") and `codegen/cast_diagnostics.rs`
  (+742/-?; 1c7b08f9, 00eefd60, 42f133bb). The latter name what a failed
  `as` expected and the failing Record key. That is content only: the
  shapes are unchanged.

### 10.6 Packages: configuration, test surfaces, finalizers

- **Configuration** (149ac2d5):
  - A package may have `src/config.ts`, module path `config`, holding only
    `export const NAME[: T] = <primitive literal>` or `export declare const
    NAME: string|number|boolean`.
  - `package_config::{parameters(source, file) ->
    Vec<ConfigParameter>, validate_inputs(&params, &inputs, file),
    resolve(&params, &inputs, file) -> BTreeMap<String, ConfigValue>}` are
    at `package_config.rs:62, 104, 127`.
  - `ConfigValue::{String, Number, Boolean}` (serde untagged, bit equality
    on f64, `package_config.rs:12`).
  - `ConfigParameter { name, type_name, default, span, .. }`
    (`package_config.rs:53`).
  - Overrides are substituted at the token level, so spans point at the
    author's file.
  - `submilli-build` re-exports `PackageConfig { overrides, values }`,
    `ConfigInputs` and `ConfigInputError` (`crates/submilli-build/src/
    config.rs:8`, `lib.rs:39`).
- **Variables** (576bc41a): stdlib `submilli:variables.get` reads
  blueprint-declared variables, gated by policy.
- **Test surfaces** (41fc3666): see §9.1 (`PackageSurface`,
  `PackageTestSurface`, `compile_package_test(_checked)`,
  `TypedAst.internal_modules`/`test_exports`, `InternalModuleExports`).
  `infer::TestModules` and `TestModule` (`infer/mod.rs:780-794`) are
  `pub(crate)`.
- **Finalizers**:
  - 18936ddf: package rule plus `session.registerFinalizer`.
  - 8dda2dd8: `runtime::invoke_finalizer_async(store, packages,
    FinalizerCall{package, key, value}) -> Result<(), FinalizerError>`. It
    restores the stored JSON through the package's
    `pkg#finalizer:argument` export.
  - The embedder side is in `crates/submilli-server/src/finalizers.rs` and
    the playground host.

### 10.7 Other carried types and library inputs

- `Shape` (`shape.rs`, unchanged) and `TypeInfoTable` (`type_info.rs`,
  unchanged). `Shape::Object.index` carries the retyped `IndexSignature`.
- `Sources`, `ModulePath` and `SourceFile`: comment-only change in
  `source.rs`.
- `narrowing.rs`: `ReferencePath` (8), `BindingId` (89), `PathElem` (119),
  `CastInfo` (302), `CastKind` (311) and `cast_info_for` (326) are
  unchanged in shape.
  - Public helpers renamed: `tuple_union_discriminant` →
    `tuple_position_discriminant`, `envs_per_path_narrowed_ty_equal` →
    `env_flow_facts_equal`.
  - New public enum `EvolvingType`. `PendingJoinKind` gains `Function` and
    `InvokedFunction`.
  - These are inference internals.
- Prelude content, which is this compiler's global scope:
  - `runtime/prelude` changed in 55 files (+4,505/-1,288), with new files
    `index.rs`, `value_of.rs`, `object/{assign, from_entries, group_by}.rs`
    and `regex/{match_all, replace_callback}.rs`.
  - Commits include 02581c65 (`Object.fromEntries/assign/groupBy`),
    697cd135 (prelude aligned with TypeScript built-ins, property setters),
    0eb34955 (Number/String gaps), e658b3e8 (`RegExpMatchArray`), e4108f74
    (`Object.values/entries` typed by argument) and ecfff0c7 (whole regex
    match typed `string`).
  - I did not diff the declaration-level surface member by member.
    Re-derive it from `cached_runtime_package_declarations()` when the pin
    moves.
- Stdlib declarations changed in 53 files: `fs` (durable, `summary`,
  `isEmpty`), `http` (`Response#json<T>`), `llm` (`Completion<T>`
  envelopes, 9e0e0a50), `session` (`registerFinalizer`, cursors), `code`,
  `git`, `skills`, `agents`, and the new `variables`. Not enumerated member
  by member.
- Discovery API (`packages.rs`): new `DocAudience`, `StdlibView`,
  `BareNameMatch`, `bare_name_note`, `ambiguous_bare_name_message` and
  `render_declarations_for`. The existing functions moved (for example
  `render_declarations` 933 → 1143).

### Sections updated by the re-survey (INT-001)

The corrections below were applied to §1–§9 on 2026-11-07, with every line
number checked again at the pin (the bullets' "§9.1" to "§9.7" mean §10.1 to
§10.7).

- **Header comment, title and opening paragraph**: they name `e983a4f3`
  as HEAD. The "STALE PIN" note is partly wrong: it lists
  `infer_with_transitive_for_owner_checked` as a contract change, but that
  function is `pub(crate)`.
- **Headline facts**:
  - "`TypedAst` has no serde derives (`typed_ast.rs:862`)" still holds,
    now at 911.
  - "Compiler-side drift ... is nil" is false for this range.
- **§1.1**:
  - Script pipeline: `compile_parsed_script` 430-502 → 711-~790,
    `parse_script` 102 → 116, the "must run before type-checking" comment
    138 → ~152.
  - `lower_patterns` now also lifts block-local types.
  - `front_end_with_transitive` 182-227 → 196-245; it calls the
    owner-aware `pub(crate)` variant.
  - Error abort 446 → 731.
  - Package pipeline: `compile_package_sources` 567-709 → 889-1035,
    `parse_package_module` 711 → 1123, plus `config` module parsing.
    `check_package` in `infer/mod.rs` 673 → 759, capabilities 643 → 966,
    authority 653 → 976, the runtime-table fill 698-700 → 1024-1026, and
    `CompiledPackage` 236 → 254.
- **§1.2**: every line number in the table, and the missing entries
  `typecheck_package_to_typed_ast`, `compile_package_configured`,
  `compile_package_test(_checked)`, `external_imports_with_stdlib`,
  `ScriptImports.tools`, `PackageSurface` and `PackageTestSurface`.
  - Phase APIs: `infer/mod.rs` 64/73/89/281/306 → 69/78/94/339/364;
    `rules/mod.rs` 30/36/52/87 → 31/41/62/83; `capture.rs:18` → 20;
    `desugar/mod.rs:212` → 214; `codegen/mod.rs` 696/713/733/741/759 →
    703/720/740/748/766.
  - Providers: `host.rs:1785/1770/1778` → 2005/1988/1996;
    `stdlib/mod.rs:263, 271-286` → 193, 201-217, and the core list gains
    `variables`.
  - The internal list gains `submilli:tools` and a second
    `submilli:number`.
  - Execution API lines are listed in §9.1. `invoke_finalizer_async` is
    missing.
- **§1.3**: `CompiledPackage` gains `test_surface`. `warnings_only`
  745 → 1157.
- **§1.4 caller table**:
  - `check.rs:24/37` → 25/38.
  - `run.rs:449/450/452/590-591` → 380/381/464/609-610.
  - `build.rs:1039` `compile_script_owned_by` → `compile_package_test` at
    1073; instantiate 1128.
  - `driver.rs:100` `compile_package_with_transitive` →
    `compile_package_configured` at 229, with `PackageSurface`.
  - `runner.rs:74/56/296-305/403/412` → 81/64/311/427/436.
  - `case_errors.rs:127` → 151, plus `typecheck_package_to_typed_ast` at
    192.
  - `catalog.rs:67` `mcp_server` → `virtual_dispatch` at 88.
  - `discovery.rs:190` still holds.
  - `packages.rs:43-935` moved (§9.7).
- **§1.5**:
  - Exports `main`/`__main_output` at `codegen/mod.rs:1802-1805` →
    1826-1829. DWARF 2044-2058 → ~2080-2090. Name section 2060-2067 →
    ~2097-2100.
  - Engine config `runtime/mod.rs:475-512` → 579-~616.
  - `ARTIFACT_SCHEMA_VERSION = 11` → 16, `artifact.rs:31-40` → 42-50, and
    the new metadata `config`.
- **§2 file sizes**: `typed_ast.rs` 1,736 → 1,827; `types.rs` 2,039 →
  2,255; `narrowing.rs` 2,036 → 2,326; `ast.rs` 1,086 → 1,159; `shape.rs`
  and `arena.rs` unchanged.
- **§2.1**:
  - `typed_ast.rs:862-944` → 911-1013.
  - The field and side-table lists lack `postfix_operand_types`,
    `inherited_static_receivers`, `unparsed_main`, `internal_modules`,
    `test_exports` and `finalizer_argument`.
  - `TypedClassField` lacks `method_signature`.
  - `InterfaceCarrier` lacks `RegExpMatchArray`.
- **§2.2**:
  - Range 15-268 → 15-271.
  - `McpCall{server, tool, args}` is now `VirtualCall{target:
    VirtualDispatch, tool, args}`.
  - `GenericMethodCall` gains `type_args`.
  - `Intrinsic` gains `ToObject`.
- **§2.3**: range 629-762 → 652-785. `For.init` is now `Vec<StmtId>`.
- **§2.4**:
  - Range 285-424 → 297-444; 30 → 32 variants.
  - "There are no ... template-literal ... types" is now false
    (`Type::TemplateLiteral`).
  - `object` exists (`Type::NonPrimitive`).
  - `IndexSignature` is `{string_keyof_includes_number, key, value,
    readonly}`, not `{value, readonly}`.
  - `{}` and `object` lower as `unknown` (`Type::lowered`).
  - Union canonicalization has new `{}` and refinement reductions.
- **§2.5**: `CastInfo` `:261-282` → 302-~325; `cast_info_for` 284 → 326.
- **§2.6** lacks these pre-resolution items:
  - `Intrinsic::ToObject` insertion;
  - `postfix_operand_types`;
  - `inherited_static_receivers`;
  - `GenericMethodCall.type_args` for runtime-generic host methods;
  - `VirtualCall` results wrapped in `Cast`;
  - `finalizer_argument`;
  - `test_exports`;
  - `method_signature` fields;
  - lifted block-local type names (`Name%<start>[%<n>]`);
  - `<iface>#@set:<p>` setter calls.
- **§2.7**:
  - `infer/mod.rs:89-106` → 116-139, plus `validate_lowered_local_types`
    (1426).
  - `validate_lowered_patterns` 1271 → 1451.
  - Codegen `check_typed` 790 → 796.
  - Q02 is no longer "undecided": the contract is "compiler-produced
    only" (`typed_ast.rs:885-910`).
  - `runtime_type_is_testable` 1234-1282 → 1325-1373.
- **§3**:
  - Size 1,403 → 1,464.
  - Structure `:20-53` → 49-84.
  - `mcp_server` → `virtual_dispatch` (`VirtualDispatch`).
  - `DefaultValue` gains `OmittedString`.
  - `FieldSig` gains `method`.
  - `IndexSignature` gains `key` and `string_keyof_includes_number`.
- **§3.2**:
  - `from_typed_ast` `:69` (it was actually 76 at e983a4f3) → 113.
  - `infer_package_checked` 306-693 → 364-777.
  - `runtime_types` 600-616 → 674-690; root exports 618-622 → 692-704.
  - `refresh_shapes()` 661 → 747.
  - Root `finalizer` handling and `internal_modules` are not mentioned.
- **§3.3**: `infer/mod.rs:107-111, 227-235, 385-397` moved (for example
  `type_only_packages` 396 → 458). Dependency `finalizer`s are hidden from
  non-owners.
- **§3.4**:
  - `artifact.rs:13-31` → 13-41.
  - `check_type_limits` 177 → 214.
  - `check_declaration_types` 1607-1636 → 1942-1971.
  - `TypeTooLarge` gains `InvalidTemplate`.
- **§4.1**: the reserved `FileId`s are `PRELUDE = u32::MAX` down to
  `VARIABLES = u32::MAX-24`, with `COMPILER = FIRST_RESERVED =
  u32::MAX-25`.
- **§4.2**: the server JSON types moved to `domain/execution_error.rs`
  (same shape); `runner.rs:549-605` moved.
- **§4.3**:
  - `narrowing_invalidation_hint` `:276-300` → 304-.
  - The other `infer/diagnostics.rs` ranges shifted (+464/-19).
  - New hint sources: likely mistakes, missing-import suggestions across
    all packages, cast-failure explanations.
  - `delete` help `infer/expr.rs:1805-1822` → around 2306.
- **§5**:
  - `typechecker/` 85,233 lines in 88 files → 95,079 in 93 files.
  - Rules table lacks `finalizers` (package-only, runs first in
    `check_package`).
  - `run_rules` 118-137 → 122-141.
  - `Date`/`WeakMap` `infer/expr.rs:1131-1155` → 1338-1362.
  - Tuple index writes `infer/stmt.rs:1832` → 1940.
  - `as` to class types `infer/expr.rs:11618` → 13112.
  - The `Inferer` range moved (struct at 848).
- **§6**:
  - The executable list lacks:
    - block-scoped `interface`/`type`/`enum` (cd3cc487);
    - several declarators per `let`/`const` and comma lists in `for`
      heads (65514466);
    - the `object` type (62205022);
    - template-literal types and `number` or template index-signature
      keys, plus numeric literal property names (aa95aef0);
    - iterable array spreads (7023e652);
    - `Object.fromEntries/assign/groupBy` (02581c65);
    - evolving arrays and uninitialized `let` inference (b70a8ea5);
    - nullable operands and number/`Error` in string `+` (bcfd2d72,
      740c7e05).
  - In the rejected table:
    - "non-string index keys" (`parser.rs:3798`) and "template-literal
      types" are no longer rejected;
    - every `parser.rs` line moved (for example class at top level
      726 → 815, mixed enums 1536 → 1663, generic function expressions
      4554 → 5041, tuple rest 3678 → 3970, `STRICT_MODE_RESERVED_WORDS`
      6284 → 6880);
    - side-effect imports now have a specific message (`parser.rs:1979`).
- **§7**:
  - `compiler_limits.rs` 139 → 146 lines; add
    `MAX_LIFTED_TYPE_ARGUMENTS`.
  - `type_size.rs` 817 → 911; `TypeTooLarge` gains `InvalidTemplate`.
  - The `parser.rs:10-13` limits are unchanged.
- **§9 Implications**:
  - "must not contain ... template-literal types" is no longer
    upstream's rule.
  - The package path is still not drivable through public API
    (`check_package`, capabilities and authority stay crate-private).
  - `typecheck_package_to_typed_ast` now exists for inspection only.

### Contract-divergence rows affected

- **CD-001** (syntax tree): still holds.
  - `parse_script` is now `compile.rs:116`; `infer`,
    `infer_with_transitive_checked` and `infer_package_checked` are at
    `typechecker/infer/mod.rs:69, 94, 364`.
  - `ParsedScript` gains `external_imports_with_stdlib`, which the row's
    method list does not name. Keep it, as an upstream method.
  - Upstream's `Ast` now also carries `lowered_local_types`, which
    inference requires when block-local types exist, plus pattern side
    tables. A replacement tree must cover what those encode, or the row
    should say they are subsumed.
  - The new public `typecheck_package_to_typed_ast` takes sources, not
    `&Ast`, so the row does not need to cover it.
- **CD-002** (diagnostic content): unaffected. `Diagnostic` is unchanged.
- **CD-003**: Rejected. No new upstream options parameter appeared.
  `compile_package_configured` takes package *config* values, not compiler
  flags.
- **CD-004** (type operators): the upstream citation `types.rs:285-424` is
  now `types.rs:297-444`, and the row's text is partly outdated.
  - Upstream now has template-literal types (`Type::TemplateLiteral {
    parts, substitutions }`, aa95aef0) and `object` (`Type::NonPrimitive`,
    62205022).
  - `Type::Refined` is used for `T & {}` narrowing (b95481fd).
  - There are still no mapped, conditional, indexed-access or general
    intersection `Type`s, and `keyof` is still resolved eagerly to a union.
  - The row should drop "template-literal" from its list of missing types.
    Any INT-005 lowering of template-literal types should target
    `Type::TemplateLiteral` with no divergence.
- **CD-005** (interface `extends`): still holds.
  - `TypeKind::Interface` (`package_declaration.rs:896-905`, comment "no
    `extends` in v1" at 894) has no `extends`.
  - `TypedInterfaceDecl` (`typed_ast.rs:1408-1416`) has no `extends`: it
    keeps flattened `property_names` and inherited members.
  - The row cites "`package_declaration.rs:20-53`" for the PD struct; the
    struct is now 49-84, and `TypeKind` is at 893.
- **CD-006** (`protected`): still holds. `Visibility::{Public, Private}`
  (`ast.rs:568-572`) is unchanged, and the parser still rejects
  `protected` (`parser.rs:903-907`).
- **CD-007** (comma and spread arguments): still holds for general comma
  expressions and call-site spread, but upstream partly moved.
  - Comma lists in `for` init and update are now accepted (65514466).
  - They are represented as `TypedStmtKind::For.init: Vec<StmtId>`
    (pre-desugar, `typed_ast.rs:694`), with the update holding several
    expressions run left to right. The update representation was not
    checked in detail.
  - Lowering `for (a, b; ...; i++, j--)` therefore needs no extension.
  - Iterable array spreads (7023e652) needed no `TypedAst` shape change.
- **CD-008** (Cargo-feature extensions): template-pattern index signatures
  are now upstream (aa95aef0), with these representations.
  - AST: `IndexSignatureAnnotation { key: TypeAnnotation, value:
    TypeAnnotation, readonly, span }` (`ast.rs:1154-1159`).
  - Typed and declaration form: `IndexSignature {
    string_keyof_includes_number: bool, key: Box<Type>, value: Box<Type>,
    readonly: bool }` (`types.rs:185-192`). It sits in
    `Type::Object.index`, `TypedInterfaceDecl.index`
    (`typed_ast.rs:1411`), `InterfaceNarrowingTest.index`
    (`typed_ast.rs:1266`), `TypeKind::Interface.index`
    (`package_declaration.rs:902`) and `Shape::Object`.
  - `key` admits `string`, `number`, a template literal with an infinite
    part, or a union of these (`infer/records.rs:1351-1360`).
  - Matching follows TypeScript's template rules (`property_keys.rs`).
  - Limit: at most one index signature per object type or interface.
    `Option<IndexSignature>` holds one, and a second signature is "duplicate
    string index signature" (`parser.rs:4155`, `infer/signatures.rs:400`).
    TypeScript's several signatures with different value types (for example
    `[k: string]: A; [k: \`x${string}\`]: B`) are therefore still not
    representable.
  - The row should drop template-pattern index signatures from its list,
    or narrow it to multiple index signatures.
  - The rest of the list is still absent upstream: tagged templates,
    labels, object-literal accessors, generic closures (`parser.rs:5041`),
    class values and construct signatures (`parser.rs:4258`), rest tuples
    (`parser.rs:3970`), mixed enums (`parser.rs:1663`), nested classes
    (`parser.rs:815`), intrinsics used as values. Tagged templates and
    labels were checked only by searching `ast.rs` for the node names
    (none found); intrinsics as values were not re-checked.
- **CD-009** (`delete`): still holds. It is rejected at
  `infer/expr.rs:2306` ("the `delete` operator is not supported").
- **CD-010** (tuple element writes): still holds. The citation
  `typechecker/infer/stmt.rs:1832` is now `:1940`, with the same message.
- **CD-011** (side-effect imports): still holds. Upstream rejects them
  with "side-effect-only imports are not supported" (`parser.rs:1979`).
- **New candidates the pin move creates**: no new row is needed for code
  that mirrors upstream. But the contract crate's copy must take on every
  shape change in §9.2 to §9.4 to stay at zero divergence. That includes
  the serialized `PackageDeclaration` changes (`virtual_dispatch`,
  `OmittedString`, `FieldSig.method`, `IndexSignature.key`/flag, two new
  `Type` variants, `RegExpMatchArray`) and the new `TypedAst` fields and
  variants.

## 11. Drift, ecfff0c7 to 88625380 (surveyed 2026-11-09)

Surveyed to `57029ce4` first (11.1 to 11.8, D-126) and to the pin after
(11.9, D-130); INT-012 moved the pin and folded both into sections 1 to 9
(11.10).

`ecfff0c7` is an ancestor of `57029ce4` (2026-11-09, "SUB-2142: Support
TypeScript utility types (#364)", upstream main): 12 commits, no merges.
1b713324 (SUB-2134), 4411dbc2 (SUB-2135), f8d3e19a (SUB-2133), 1b4bb4bc
(SUB-2140), f8b559ec (shorter prompt, guidance moved into messages), 6deaa4a9
(SUB-2138), 9fb6ccb0 (SUB-2146), 167eb88c (SUB-2143), 1597356f (SUB-2147),
8e1bf74f (SUB-2145), a9892b55 (SUB-2148), 57029ce4 (SUB-2142). Method as in
§10: `git diff ecfff0c7 57029ce4`, attribution with `git log -S`, lines from
`git show 57029ce4:<path>`. Design notes: `plans/sub-2142-utility-types.md`,
`plans/sub-2148-index-reads.md`. The workspace version, `submilli-wasm`,
`diagnostics.rs`, `compiler_error.rs`, `compiler_limits.rs`, `shape.rs`,
`type_info.rs`, `span.rs`, `mangle.rs`, `type_walk.rs`, `doc_comment.rs`,
`rendering.rs` and `lexer.rs` are unchanged. Of the 25 mirrored files, 10 have
new blobs: `ast.rs`, `lower_local_types.rs`, `package_declaration.rs`,
`runtime/mcp.rs`, `runtime/tools.rs`, `type_rendering.rs`, `type_size.rs`,
`typechecker/infer/narrowing.rs`, `typed_ast.rs`, `types.rs`.

**11.1 API.** No public signature changed. `parse_script` is at
`compile.rs:116`; `infer`, `infer_with_transitive_checked`,
`infer_package_checked` and `check_declaration_types` moved to
`typechecker/infer/mod.rs:73, 98, 380, 2006`. New root re-exports:
`TypeParameterAnnotation` (ast), `GenericParameters` (package_declaration),
`MaybeMissingLocal` (typed_ast). `ARTIFACT_SCHEMA_VERSION` 16 to 17
(`crates/submilli-build/src/artifact.rs:42`, 8e1bf74f).

**11.2 `TypedAst`** (`typed_ast.rs`, 1,827 to 1,909 lines).

- `TypedChainPart::Constraint { result_ty, span }` (:306, 8e1bf74f): a view
  through a proven generic constraint that, unlike `NonNull`, keeps nullish
  values for a following `?.`.
- `struct MaybeMissingLocal { message, has_present_flag }` (:894, a9892b55).
- New fields of `TypedAst` (:931): `call_spread_index_reads`,
  `call_spread_values`, `tuple_call_spread_sources` (`BTreeSet<ExprId>`,
  :933, :964, :966, 6deaa4a9; inference builds a synthetic `ArrayLiteral` and
  `IndexAccess` reads of it); `maybe_missing_locals: HashMap<Span, _>` (:940),
  `widened_missing_reads: HashMap<ExprId, Type>` (:950), `widened_bindings:
  HashSet<Span>` (:962) (a9892b55; std hashed collections with `RandomState`,
  which the mirror cannot copy under D-069: upstream SUB-2164 switches them to
  ordered maps, D-126); `missing_reads_undefined: BTreeSet<ExprId>` (:956,
  57029ce4).
- New methods `written_type` (:1634), `written_binding_type` (:1642).
- `generics: Vec<String>` became `GenericParameters` in `TypedFunction`
  (:1135), `TypedClassMethod` (:1454), `TypedInterfaceDecl` (:1468),
  `TypedInterfaceMember::Method` (:1477), `TypedTypeAliasDecl` (:1524).
- Same shape, new content: `GenericCall`/`GenericMethodCall` set `is_generic`
  by `lowers_to_erased_slot` (was a bare `TypeVar`) and `return_cast` by
  `return_erases_to_object_slot` (`generic.rs:358`); `IndexAccess` on an
  erased receiver is legal; a missing read that reaches a check is retyped
  `T | undefined`, as is an unannotated maybe-missing `Let`/`Const`. Codegen
  decides each read from `source_type`.

**11.3 `Type`** (`types.rs`, 32 to 34 variants). `KeyOf(Box<Type>)` (:453)
and `IndexedAccess { object, index }` (:458), present only while an operand
mentions a type parameter and lowered like one. A utility type over a type
parameter is `AliasRef { mangled: prelude("Partial"), .. }`, so `AliasRef` is
no longer a recursion back-edge only; a concrete application evaluates (object
results of `Partial`, `Required`, `Readonly`, `Pick`, `Omit` labelled `Alias`,
others bare; `Uppercase<string>` is `Alias { Uppercase, [string], ty: string }`).
New public methods: `holds_undefined` (:481), `has_type_parameter_member`
(:492), `names_undefined` (:507), `indexed_access` (:530), `indexes_by_name`
(:540), `lowers_to_erased_slot` (:819), `is_utility_application` (:827),
`is_type_operator` (:835; the last two call
`typechecker::infer::utility_types`). `IndexSignature::read_ty` returns `V`,
not `V | undefined` (:226).

**11.4 `PackageDeclaration`.** `struct GenericParameters { names,
constraints: Box<BTreeMap<String, Type>> }` (:897) with `Deref<Target =
[String]>`, `unconstrained`, `IntoIterator`; it serializes as an object, not
an array. `generics` retyped in `ValueKind::Function` (:874),
`TypeKind::Interface` (:963), `Alias` (:986), `Class` (:1000),
`MethodSig.generics` (:1080). The type visitors walk constraints and the new
variants.

**11.5 Diagnostics.** `Diagnostic` is unchanged. Content: the SUB-2105
record-read help is removed; f8b559ec moved prompt guidance into messages
(`parsed_json_read_help`, a "add `| null`" suffix on failed casts of `null`,
remedies in host errors); new checks use tsc's wording (TS2344 constraints,
TS2536, TS2502, TS2556 "A spread argument must either have a tuple type or be
passed to a rest parameter"); `MissingValueError` texts (row missing-value of
`docs/divergences.md`). The DIA parity table takes these at INT-012's pin.

**11.6 Limits.** `type_size.rs` counts the new variants; `tree_height.rs`
counts constraint annotations; `substitute_bounds` builds under the type
budget.

**11.7 Library inputs.** The prelude declares 15 utility aliases with
self-referencing bodies and constraints (`runtime/prelude/utility_types.rs`;
`Pick<T, K extends keyof T>`, `Omit<T, K extends string | number>`,
`Parameters`/`ReturnType<T extends (...args: never[]) => unknown>`, string
mappings over `S extends string`), and `MissingValueError extends Error`
(`error.rs:68`). Temporal `from`, `compare` and `equals` take like-type bags
with an overflow option (f8d3e19a); `RegExpConstructor` gains `@call`
(1b4bb4bc); `console.log` is `(...rest: unknown[])` (6deaa4a9); stdlib
declarations change only in the form of `generics`.

**11.8 Runtime semantics.** A read of a missing element or key throws
`MissingValueError`; writes keep `RangeError`. Spread arguments execute.
Generic `o[k]` reads and writes go through the record path.

**Effect on this repository** (D-126, D-127). INT-012 mirrors the changed
files and moves the parity crate, the declarations and the global scope.
CD-004 narrows to what `Type` still cannot express; CD-007 keeps the comma
only. INT-004 to INT-007 lower to the new shapes; INT-010 lowers missing
reads to the shipped tables.

**11.9 To `88625380`** (surveyed 2026-11-09, D-130). Four commits after
`57029ce4`: 7fb0831e (SUB-2163), 73fe802c (SUB-2164), 00868ded (SUB-2165,
SUB-2166), 88625380 (SUB-2167). Of the mirrored files only `span.rs` and
`typed_ast.rs` change, and `lib.rs` exports one more module.

- `typed_ast.rs`: `maybe_missing_locals`, `widened_missing_reads` and
  `widened_bindings` are `BTreeMap`/`BTreeSet` (73fe802c), so the mirror needs
  no divergence; new field `package_root_module: Option<ModulePath>` (:1045,
  7fb0831e), the root module of a package (`None` for a script), which
  package rule checking uses to report module diagnostics in path order.
- `span.rs`: `Span` and `FileId` derive `PartialOrd` and `Ord` (73fe802c).
- `lib.rs`: `pub mod compile_capabilities` (7fb0831e), with
  `derive_package_requirements` public, and `authority::analyse` public. The
  rules gain public entry points over a supplied `TypedAst` and declarations
  (`check_script_submilli`, `check_package`, `check_package_submilli`),
  which INT-008's parity tests call; not part of the mirror. (The first
  survey of this range named a `rules::analyse`; there is none.)
- `for…in` (00868ded) lowers in the parser to a `for-of` over
  `held === undefined || held === null ? [] : Object.keys(held)`, with the
  object held in a `let` and the key copied to an outer variable when the
  loop names one: no `TypedAst` node.
- SUB-2167 (88625380) changes codegen and the type checker only: updates
  through an index signature, presence through an optional chain into a
  generic local, the group message under `?.`, and a use whose type names
  `undefined` retyped as a check (the answer to SUB-2155's open question).

**11.10 Sections updated by the re-survey (INT-012).** On 2026-11-09, at
`88625380`:

- Every line number in sections 1 to 7 that names an upstream file was
  mapped from `ecfff0c7` to the pin through the two versions' diff
  (unchanged lines exactly, implicit `:N` references by the file their
  paragraph names; the bare `(N)` numbers of §1.2's phase APIs after review
  round 1), and by hand where a cited line itself changed
  (`artifact.rs:42`, the version; `case_errors.rs`'s package entry; the
  body of `runtime_type_is_testable`; the `for…in` row, removed);
  `discovery.rs` did not change. Section 8 keeps its own commits' numbers.
- Header comment, title, opening paragraph and the history headline: the
  pin.
- §1.2: the public rules over a supplied `TypedAst` (`check_package`,
  `check_script_submilli`, `check_package_submilli`, 7fb0831e), and
  `derive_package_requirements` and `authority::analyse` public.
- §1.5: `ARTIFACT_SCHEMA_VERSION` 17.
- §2: file sizes; `GenericParameters` in the typed declarations; the
  missing-read and spread side tables, `package_root_module`,
  `MaybeMissingLocal`, `written_type` and `written_binding_type` (§2.1);
  `TypedChainPart::Constraint`, `is_generic` and `return_cast` by erased
  slot, `IndexAccess` on an erased receiver (§2.2); 34 `Type` variants,
  `KeyOf`, `IndexedAccess`, utility `AliasRef`s, the new methods and
  `read_ty` (§2.4); spread and missing-read pre-resolution (§2.6).
- §3: `GenericParameters`, its serialization and the visitors that walk
  bounds; artifact v17.
- §4: the snapshots the pin deleted, `MissingValueError` messages, prompt
  guidance in messages and tsc's wording for the new checks.
- §5: the public package rules; sizes marked as `ecfff0c7`'s.
- §6: `EXCLUDED.md` counts; spread arguments, `for…in`, bounds, `keyof`,
  `T[K]` and the utility types, Temporal like bags, callable `RegExp` and
  `MissingValueError` executable; the `for-in` rejection row removed;
  missing reads at run time.
- §7: `type_size.rs` and `tree_height.rs`.
- §9: the package path is public; the utility types, bounds and match reads
  in the global scope; `KeyOf`, `IndexedAccess` and utility `AliasRef`s
  representable.

## 12. Drift, 88625380 to b13b1727 (surveyed 2026-11-13)

`88625380` is an ancestor of `b13b1727` (2026-11-13, "SUB-2110: Allow
several index signatures per object type (#394)", upstream main): 27
commits, no merges: f7e21f1c, b89d9a03 (SUB-2171), 4cc725be (SUB-2169),
928eb62b (SUB-2173), e6119cd0, 5ec8363b, 56592a4d, d790d249, 5ae962cb
(SUB-2193), d69d6285 (SUB-2190), cd05ad27, a8d20218 (SUB-2189), ab6c08a4
(release 0.6.2), 988c04d1 (SUB-2201), e42f70f9, 13f9aa30 (SUB-2254),
b0e2595a (SUB-2262), 7355f424 (SUB-2208), 1459060e (SUB-2265), c303ebed
(SUB-2252), ff05f462, 11cc6b24 (SUB-2258), 56af0e09, 7aca78d9 (SUB-2276),
6c096261, 1fe809b2 (SUB-2282), b13b1727 (SUB-2110). Method as in §10 and
§11: `git diff 88625380 b13b1727`, attribution with `git log -S`, lines
from `git show b13b1727:<path>`. The workspace version is 0.6.2 (0.6.1),
`submilli-wasm` 0.2.0 (0.1.12, d790d249). Of the 26 mirrored files, 17
have new blobs: `ast.rs`, `compiler_limits.rs`, `lower_local_types.rs`,
`mangle.rs`, `package_declaration.rs`, `runtime/mcp.rs`, `runtime/number.rs`,
`runtime/tools.rs`, `shape.rs`, `span.rs`, `type_info.rs`,
`type_rendering.rs`, `type_size.rs`, `typechecker/infer/narrowing.rs`,
`typechecker/infer/utility_types.rs`, `typed_ast.rs`, `types.rs`.

**12.1 API.** No entry point's signature changed (`parse_script`,
`compile.rs:121`; `infer`, `infer_with_transitive_checked`,
`infer_package_checked`, `typechecker/infer/mod.rs:75, 100, 386`). New
public module `functions` (7355f424: `@functions/<name>` modules compiled,
installed and invoked by the host: `compile_function_set`,
`invoke_function_async` and their types) and `stdlib::functions::Escalated`;
new root re-exports `MethodOverload`, `FunctionArgumentCheck`,
`FunctionInvokePlan`, `PredicateKind`, `split_index_signatures`,
`stored_index_signatures`. `FileId::FUNCTIONS` (`span.rs:45`) is a new
reserved file (`submilli:functions`), and `FIRST_RESERVED` is one lower.
`mangle::function_argument` and `function_invoke` name the hidden exports
of a `@functions` module. `ARTIFACT_SCHEMA_VERSION` 17 to 19.

**12.2 `TypedAst`** (`typed_ast.rs`, 1,965 to 2,009 lines).

- `TypedInterfaceDecl` gains `extends: Vec<Type>` (1fe809b2, CD-005) and
  `more_indexes` (b13b1727, CD-013); `InterfaceNarrowingTest` gains
  `more_indexes`.
- `TypedClassDecl` gains `generics` and its `extends` is a `ClassExtends`
  with the parent's type arguments (c303ebed); `runtime_class_parameters` is
  gone.
- `authored_arguments` holds `TypedArrayElement`s (a spread argument is
  `Spread`, c303ebed); `record_authored_arguments` and
  `authored_call_arguments` take and give them.
- `function_invoke: Option<FunctionInvokePlan>` (7355f424).
- `InterfaceCarrier::{FunctionAny, Function(Type)}` (c303ebed): an
  interface's value may be a function.
- Same shape, new content: a call node's `type_predicate` may be an
  assertion (7aca78d9), and a `TypedFunction` that asserts returns `void`.

**12.3 `Type`** (`types.rs`, 2,394 to 2,847 lines; 34 to 37 variants).
`Mapped`, `Conditional` and `Intersection` with `MappedModifier`
(1459060e, SUB-2265, CD-004), each present only while it stays generic and
lowered like a type parameter, but an intersection with a primitive member
(used as the primitive: `peel`) and a callable intersection of functions
(an overload set, not erased). Upstream's intersection keeps its members in
operand order (callable intersections resolve overloads left to right),
where CD-004's proposal said sorted as a union's: this compiler mirrors
upstream's `Type::intersection`, so it is no divergence. `Type::Object`
gains `more_indexes` (b13b1727, CD-013), with `split_index_signatures`,
`stored_index_signatures` and `IndexSignature::is_string`; upstream's
`named_index` (the signature a name reads through without a resolver)
reads `property_keys`, its inference's, and is not mirrored.
`TypePredicate` gains `kind: PredicateKind::{Guard, Asserts,
AssertsTruthy}` (7aca78d9, SUB-2276, CD-012). New methods `intersection`,
`unboxed_union_primitive`, `is_boxed_union`; `peel` reads through a
primitive intersection; `is_type_operator`, `lowers_to_erased_slot` and
`stringifies_to_undefined` know the new variants.

**12.4 `PackageDeclaration`** (`package_declaration.rs`, 1,561 to 1,790
lines). `TypeKind::Interface` gains `extends: Vec<Type>` (1fe809b2) and
`more_indexes` (b13b1727), both skipped when empty; its members are every
member the interface resolves. `MethodSig` gains `overloads:
Vec<MethodOverload{generics, params, ret, predicate}>` (1fe809b2: a member
of an intersection of function types, an interface instance union's
methods combined), with `MethodSig::signatures`. `PD::static_interface_of`
and `collect_static_value_bindings` (c303ebed). The type visitors walk the
bases, the overloads, every index signature and the new `Type` variants.

**12.5 Diagnostics.** `Diagnostic`, `CompileError` and `CompilerFailure`
are unchanged. Content: SUB-2201, SUB-2258 and the others below are
run-time changes; 13f9aa30 checks the closure arity as a declaration rule;
b0e2595a names the value `JSON.stringify` has no text for; a host function
past `MAX_FUNCTION_PARAMS` is a codegen `Limit` (it was a module the engine
did not load). The DIA parity table takes these at the pin.

**12.6 Limits.** `MAX_OPEN_INTERSECTIONS` 4 and `MAX_FUNCTION_PARAMS` 1,000
(`compiler_limits.rs`); `TypeTooLarge::InvalidIntersection`; `type_size`
counts and maps the new variants and every index signature; `TypeLimits`
holds method comparisons and open intersections.

**12.7 Library inputs.** The prelude's `Number(value)` takes a `boolean`
too (56592a4d); an internal value function gains a parameter
(`__value_member`). No declaration of the runtime's packages holds a base,
an overload, a second index signature or one of the new `Type` variants.

**12.8 Runtime semantics.** Fixed at the pin, each with its run test now
passing and its ledger entry removed (D-190): `%` is ECMAScript's remainder
(SUB-2201); a value at a static interface and its read (SUB-2252);
`Number#toString(radix)`, `toPrecision` and `toExponential` edges
(SUB-2255, SUB-2256); `"".repeat(Infinity)` throws (SUB-2257);
`localeCompare` (SUB-2258); `Object.hasOwn(null)` throws `TypeError`
(SUB-2260); a `main` of a number literal union (SUB-2264) and of type
parameters (SUB-2248); a method on a value of a wrapper interface
(SUB-2266); an array iterator's `toString` tag (SUB-2275); a static binding
read before its declaration (SUB-2246); `Number` of two signs (SUB-2250);
a member or operator on a value of a bare alias reference (SUB-2273); a
method on a union of one interface's instances dispatches (SUB-2274; its
result's keys are still sorted, SUB-2168). `JSON.stringify` of a value of no JSON text throws
`MissingValueError` (was `cast failure`): the named error the operator's
O-126 decides (SUB-2262, `b0e2595a`). Changed but not fixed: `parseInt` is
the nearest double in radix 10 only (SUB-2250), and a host function past
1,000 parameters is a codegen `Limit` (SUB-2253).

**Effect on this repository** (D-221, D-222). INT-017 mirrors the changed
files, moves the parity crate (and `submilli-wasm` 0.2.0), the declarations
and the global scope's renderer, and builds CD-004, CD-005 and CD-013 in
the lowering; CD-012 is lowered since INT-036 (D-291; INT-006's until D-227,
INT-021's until D-280). A caller's overloaded method
(`MethodSig::overloads`) renders as TypeScript's overloads, and a call of
one is a planned refusal (row `overloads`), as the lowering's call names
one signature.

**12.9 Sections updated by the re-survey (INT-017).** On 2026-11-13, at
`b13b1727`:

- Every `file.rs:N` citation in sections 1 to 7 of a file that changed was
  mapped from `88625380` to the pin through the two versions' line diff
  (`difflib`, unchanged lines exactly; two that cite a changed line, the
  artifact version and the parser's index signature error, by hand), and
  the bare `:N` references of §3.1, §3.2 and §3.4 by the file their
  paragraph names. Section 8 keeps its own commits' numbers.
- Header comment, title, opening paragraph and the history headline: the
  pin; `submilli-wasm` 0.2.0; `ARTIFACT_SCHEMA_VERSION` 19 (§1.5, §3.4).
- §2: file sizes; `function_invoke`, `authored_arguments` of
  `TypedArrayElement`s, `runtime_class_parameters` gone, `TypedClassDecl`'s
  generics and `ClassExtends`, `InterfaceNarrowingTest` and
  `TypedInterfaceDecl` (§2.1); 37 `Type` variants with `Mapped`,
  `Conditional`, `Intersection`, `more_indexes`, `PredicateKind` and the new
  methods (§2.4); `Shape::Object`'s `more_indexes`.
- §3: `TypeKind::Interface`'s `extends` and `more_indexes`, `MethodSig`'s
  `overloads` and `MethodOverload`, the static-binding methods.
- §6: several index signatures in one type are accepted.
- §7: `MAX_FUNCTION_PARAMS`, `MAX_OPEN_INTERSECTIONS`,
  `TypeTooLarge::InvalidIntersection`, what `type_size` counts.

## 13. Drift, b13b1727 to aa40a204 (surveyed 2026-11-13)

`b13b1727` is an ancestor of `aa40a204` (2026-11-13, upstream main, the
squash merge of PR #397): five commits, no merges: ad1e7d5b (verification
only), fed090a1 (SUB-2280), 7816f114 (SUB-2205), 3bb86a8c (SUB-2288),
aa40a204 (SUB-2285). Method as in §12: `git diff b13b1727 aa40a204`, each
file of the contract compared with its new place
(`git diff --no-index`). The workspace version stays 0.6.2,
`submilli-wasm` 0.2.0, `ARTIFACT_SCHEMA_VERSION` 19.

**13.1 The contract is a crate, and the API is the `FrontEnd` trait**
(aa40a204, SUB-2285). `crates/submilli-front-end` (published as
`submilli-front-end` 0.6.2; dependencies serde, unicode-ident and
unicode-width; lints `unsafe_code = "forbid"` and the safety set denied
outside tests; a `test-support` feature of fault-injection hooks, off in
every build that ships) holds the files this repository mirrored, at the
same module paths under `src/` except: `ast.rs` is `syntax.rs` (only the
items the typed tree carries: `BinOp`, `BindingKind`, `ExprId`, `Ident`,
`PostfixOp`, `StmtId`, `UnOp`, `Visibility`), `typechecker/infer/narrowing.rs`
is `narrowing.rs`, `typechecker/infer/utility_types.rs` is
`utility_names.rs` (the names only), `lower_local_types.rs` is
`local_type_names.rs` (the names only), `runtime/number.rs` is
`number_format.rs`, and the constants of `runtime/tools.rs` and
`runtime/mcp.rs` are `mangle::{TOOLS_PACKAGE, TOOLS_MODULE_NAME,
MCP_MODULE_NAME}`; `type_info.rs` (`TypeInfoTable`) stays the engine's. The
engine re-exports the crate's modules at their old paths (`lib.rs`). Items
that were crate-private and that the engine calls are public now, marked
`#[doc(hidden)]` (`CompilerFailure::with_span`, `with_stage`,
`CompileError::with_limit_span_cut`, `validate_span`, the arenas' helpers,
`literal_units`, the renderers' writers and `CopyBudget`,
`MethodSig::{from_function_type, try_map_types, append_signatures}`,
`TypeLimits::{compare_methods, enter_intersection}`,
`Type::{is_callable_intersection, interface_instance_union_members,
primitive_union_members}`, `TypedAst::has_string_index`, ...);
`types::named_index` (which read the engine's `property_keys`) left the
contract. The bodies changed only to checked arithmetic and no-panic forms
of the same results (`doc_comment.rs`, `diagnostics.rs`'s tab stops,
`span.rs`'s line index, `literal_units.rs`, `type_size.rs`,
`package_declaration.rs`'s namespace pruning without `expect`), and
`CopyBudget::check_substitution` takes a lookup function where it took the
engine's `TypeParamSubstitution`.

`front_end.rs` (new) is the API. `FrontEnd: Send + Sync` has
`parse_script(&self, source: String, file: FileId) -> Box<dyn
ParsedScript>` and `check_package(&self, &PackageRequest) ->
Result<CheckedPackage, CompileError>`; `ParsedScript: Send` has `source`,
`file`, `diagnostics`, `has_errors` (any `Error`), `imports() ->
Result<Vec<String>, CompileError>` ("each non-relative specifier as
written, once, in source order"; what each is, is the engine's) and
`check(self: Box<Self>, &ScriptRequest) -> Result<CheckedScript,
CompileError>`. `ScriptRequest { owner: ScriptOwner, prelude, host, stdlib,
dependencies, transitive, mcp }` (`ScriptOwner::{Main, Package(&str),
Test(PackageTest { owner, surface, importer })}`), `PackageRequest { name,
root_module, modules: &[PackageModule { path, file }], sources, prelude,
host, stdlib, dependencies, transitive, config, surface }`, `CheckedScript
{ typed_ast, diagnostics }`, `CheckedPackage { typed_ast, declaration,
diagnostics }`; `PackageSurface` and `PackageTestSurface` moved here from
`compile.rs`. The trait's promises: deterministic output, a front end runs
on a stack it sizes itself, its diagnostics are complete for its own
checks, and a program it can build a tree for comes back with its errors
among the diagnostics, while one it can't is `Err` with them, and then the
engine's rules don't run.

The engine's side (`crates/interpreter`): `EngineFrontEnd` (its parser,
inference and TypeScript rules, `front_end.rs`), `runtime_declarations()`
and `script_request(stdlib)`; `compile_parsed_script(Box<dyn ParsedScript>,
filename, &ScriptRequest)` and `check_parsed_script` (`compile.rs:77, 108`)
run `ParsedScript::check`, then `rules::check_script_submilli` over the
tree, then `capture`, `desugar` and codegen;
`compile_package_request(&dyn FrontEnd, &PackageRequest)` (:274) does the
same for a package. Import classification is `imports::classify_imports(&[String],
stdlib) -> ScriptImports` (with `functions: bool` for `@functions`).
`parse_script` is crate-private now (:811); `typecheck_checked`,
`typecheck_to_typed_ast`, `typecheck_package_to_typed_ast`, the
`compile_script*` and `compile_package*` entry points and their adapters
stay, over `EngineFrontEnd` (:511-800); `compile_parsed_script_timed*`,
`compile_parsed_script_with_transitive*`, `compile_package_test*`,
`typecheck_parsed_checked`, `compile_package_with_transitive_checked_for`
and `compile_package_configured` are gone (callers build a request, with
the new `package_sources(&[PackageSourceModule]) -> Result<Sources,
CompileError>` and `package_modules(&Sources) -> Vec<PackageModule>`,
`compile.rs:250, 263`). `compiler_thread::run` gives
`CompilerFailure::Unavailable` for a thread that cannot start or work that
panics, and runs work in place on a thread it started.

**13.2 Failures.** `CompilerFailure` gains `Unavailable { message }` (the
compiler did not run; it says nothing about the program, and callers must
not report it as the program's error): no stage, no span,
`Display` "compiler unavailable: <message>", `into_diagnostics` an error at
`FileId::COMPILER` with no help; `CompileError::unavailable()` returns it.

**13.3 Files and packages.** `FileId::COST` (`u32::MAX - 26`, display
`submilli:cost`) is a new reserved file, and `FIRST_RESERVED` is one lower
(7816f114, SUB-2205). The core standard library gains `submilli:cost`
(`report(entry: { label?, usage?: { [k: string]: number }, usd? })`), the
second of its alphabetical list, so `stdlib_package_declarations()` has 14.
`Sources::iter` is new.

**13.4 `TypedAst`, `Type`, `PackageDeclaration`.** No shape changed: the
same items, fields, variants and serde forms (`git diff --no-index` of each
file shows only paths, visibility and checked arithmetic, 13.1).

**13.5 Back end.** fed090a1 (SUB-2280) hides the iterator protocol's slots
from `Object.keys`; 3bb86a8c (SUB-2288) registers the validator's
environment descriptors of a generic interface, which fixes the ledger's
script 168. The engine's rule `callable_arity` (a closure ABI's 255 slots,
SUB-2254) now runs on every front end's tree, since the engine's pipeline
runs its Submilli rules after `ParsedScript::check`.

**Effect on this repository** (D-224, D-226). INT-018 deletes the mirror
`crates/submilli-tsc-contract` and its provenance stage, depends on the
crate at the pin, implements `FrontEnd` (`TscFrontEnd`), reports
`Unavailable` from its compile thread, embeds the 14 standard-library
declarations, and runs the parity harness's run tests through
`compile_parsed_script`. No contract row is needed: CD-001's subject
(upstream's `infer` and `parse_script` over its `Ast`) is no contract item
any more, and CD-004, CD-005, CD-012 and CD-013 are in the crate as
before.

## 14. Drift, aa40a204 to 3f7ba121 (surveyed 2026-11-15)

`aa40a204` is an ancestor of `3f7ba121` (2026-11-15, upstream main at the
start of INT-029, D-237): 18 commits, no merges, 5c091c26 (SUB-2202) to
3f7ba121 (SUB-2332), `04d42626` (SUB-2137) among them. Method as in §13:
`git diff aa40a204 3f7ba121 -- crates/submilli-front-end`, nine files, 659
lines added and 48 removed, each hunk read; the engine's side read where
the contract's documentation names it. The workspace version stays 0.6.2,
`submilli-wasm` 0.2.0, `ARTIFACT_SCHEMA_VERSION` 19, and the `FrontEnd`
trait, its requests and results (`front_end.rs`) are unchanged.

**14.1 Call and construct signatures are structural** (105bb1cb, SUB-1524).
An interface's call signature was its method `@call` and its construct
signature its method `new` (§2.4, §3), so a quoted member of either name
was callable or constructible (I-125). Now:

- `TypeKind::Interface` gains `call: Option<MethodSig>` and `construct:
  Option<MethodSig>` (each with its overloads; serde: absent when `None`),
  apart from `methods`; `TypeKind::{has_signature, interface_member,
  interface_members}` read them by `MemberKey`. The package declaration's
  type walks (`type_symbol_types`, `PackageShapeCollector`) visit them.
- `TypedExprKind::MethodCall`, `GenericMethodCall` and
  `TypedChainPart::MethodCall` take `member: Member` where they took
  `name: Ident`: `Member::{Named(Ident), CallSignature(Span),
  ConstructSignature(Span)}` (a signature's span is the callee's), with
  `key() -> MemberKey<'_>` (`Named(&str)`, `Call`, `Construct`),
  `as_named`, `is_named`, `is_call_signature`, `symbol` and `span`;
  `MemberKey::{is_named, symbol, describe}`. A method of any name is a
  method, `@call` and `new` included.
- `mangle::{call_signature, construct_signature}`: a host function behind
  a signature is `<iface>#<call>` or `<iface>#<new>` (so the prelude's
  values `…Constructor#@call` and `…#new` are now `…#<call>` and
  `…#<new>`, and the `X.new(...)` alias is gone).
- `TypedInterfaceMember::{CallSignature, ConstructSignature} { span,
  generics, params, return_type, doc }` (the span from the opening
  parenthesis, or the `new` keyword, to the member's end).
- `InterfaceNarrowingTest.call: Option<Type>` (serde: absent when `None`):
  the interface's call signature as a function type, which a value
  satisfies only by being callable, a closure or a hybrid shape
  (`codegen/cast_check.rs` tests a shape for the callable shape); it is no
  member of `members` or `methods`, and upstream records no runtime test of
  its types (`record_runtime_type_test_inner` follows `members` and the
  index values). The `Function(T)` carrier is the `call`'s type where it is
  assignable to the interface (`non_shape_interface_carriers`).

**14.2 Generic function types** (04d42626, SUB-2137).

- `Type::Function` gains `generics: GenericParameters` (serde: absent when
  empty), its own type parameters, which appear inside as `TypeVar`s and,
  like a mapped type's key, differ from every type parameter in scope;
  `type_size::{child_count, for_each_child, map_children}` count and visit
  their bounds; `type_rendering` writes `<T extends C, U>(…) => R`. New
  helpers: `Type::{with_positional_type_parameters, is_generic_function,
  with_type_parameters}`, `type_size::{free_type_vars,
  rename_capturing_binders, any_node, substitute_type_vars}`,
  `GenericParameters::is_empty` (and `Eq`, `Ord`), `MethodSig::function_type`;
  `MethodSig::from_function_type` keeps the type's generics, and
  `utility_names::holds_type_parameter` no longer counts a `TypeVar` a
  generic function type inside binds.
- `TypedExprKind::CallClosure` gains `type_args: Vec<Type>` (the call's
  type arguments for a callee of a generic function type, empty
  otherwise), and `Closure` gains `generics` (a generic closure's own,
  bound by position). `TypedExprKind::InstantiateFunction { value,
  type_args }` (new) converts a value of a generic function type to a
  non-generic function type, once; any other conversion is a front end's
  error. `GenericMethodCall.type_args` now also carries a program's own
  generic method's arguments.
- Upstream's `interface_full_form` writes a generic method as a generic
  function type (`method_value_type`), where it left it out before.

**14.3 `switch` exhaustiveness for the engine's rule** (8d397503, SUB-2289).
`TypedStmtKind::Switch` gains `unmatched: Option<UnmatchedCases>` (`values`,
`discriminant_key`, `discriminant_ty`, `reads_typeof`): what the cases of a
`switch` without `default` leave unmatched, `None` when they match every
value or there is a `default`. The engine's rule pass
(`rules/exhaustive_switch.rs`, run on every front end's tree) reports
"non-exhaustive `switch`" from it (row `exhaustive-switch`, O-101). The same
commit renames the rule `main_required` to `main_entry` (§5.1), which also
reports a package that declares `main` in the rule pass (`run_package`,
row `main-required`), and runs `exhaustive_switch`, `super_call`,
`callable_arity`, `main_entry`, `doc_consistency` and
`capability_consistency` in that order (`run_submilli_rules`).

**14.4 Other items.** `Utility::FlatArray` joins `utility_names::Utility`
(`ALL` has 16): the prelude's `FlatArray<Arr, Depth extends number>` is an
alias whose body applies itself, which upstream's checker evaluates
(8c600827, SUB-2203). `Type::indexes_by_name` holds for a class instance
too (`ClassRef`).

**14.5 The prelude** (the declarations at the pin, regenerated). `JSON`
(an interface of static dispatch and a constant), `assert` (a function),
`Function` (an interface with `length`), `FlatArray`, `BigInt.fromString`
(a method for front ends only; the back end's `Intrinsic::BigIntFromString`,
no host function of its name), a number index signature of `String`,
`Uint8Array`, `RegExpMatchArray` and `RegExpExecArray`, and the match arrays'
base `Array<string | undefined>` are declared since 5c091c26 (SUB-2202); a
constructor's call or construct signature is its `call` or `construct`
(14.1); `Array#flat` is `flat<A, D extends number>(depth?: D):
FlatArray<A, D>[]`; the hidden values `__value_call` and `__value_construct`
are new and `__value_member` takes three parameters; each `Temporal`
constructor gains a static `fromJson(value: unknown)` (3f7ba121, SUB-2332),
so `Temporal.Instant.fromJson(v)` checks and lowers as a method call where
it was TS2339 (O-112: the prelude's members). The host packages' and the
standard library's declarations are unchanged.

**14.6 Back end.** The re-run of the parity crate's ledger (D-190): the
defects SUB-2244, SUB-2245, SUB-2247, SUB-2249, SUB-2259, SUB-2269,
SUB-2293, SUB-2294, SUB-2295 and SUB-1848 are fixed at the pin, SUB-2168
for an iterator's result (scripts 127 and 142; a parsed object's key order,
script 108, stays) and SUB-1832 for a property read through an interface a
string, an array or a byte array carries (a method called through one,
scripts 133 and 150, stays). No new failure.

**Effect on this repository** (D-240). INT-029 moves the git dependency
to the pin and the lowering to the new shapes: a call signature is the
entry's `call` and the declaration's `TypedInterfaceMember::CallSignature`,
a call through one a `Member::CallSignature` at the callee's span, a
member named `@call` a member (I-125), and an interface's runtime test
writes the call signature as its `call`. The global scope renders `call`
and `construct` as TypeScript's signatures, every method by its name, and a
generic function type with its type parameters; `FlatArray` is an upstream
utility written as TypeScript's text; the internal file adds the members
SUB-2202 declares only where a prelude lacks them and keeps a match array
TypeScript's `Array<string>`. What stays `not-lowered`: a generic function
type, a value of one and `InstantiateFunction`, a generic closure, a
generic method's or a generic call signature's function type in a runtime
test (INT-038 since D-280 and INT-049 since D-322, which split the row:
INT-038 lowers a generic function type as the whole type of a value, a
value of one, `InstantiateFunction`, a generic closure and a call with
`CallClosure.type_args`, D-323; INT-048 the other `InstantiateFunction`
conversions, a conditional callee's generic branch at the call's type
arguments, an interface of one call signature, a union of function types,
a cast and an assignment whose value is read, with the rule of row
`generic-value-conversions`, STC0036, D-326; INT-049 the generic function
types inside other types and the runtime test's, D-328, upstream's
`method_value_type` and `interface_signature`, the latter's type
parameters bound by the type as the contract asks of a type variable); `switch` and its `unmatched` (INT-055, D-359; was INT-022; lowered since INT-055, D-367); labels (INT-058, D-359; lowered since INT-058, D-397, with the contract's own `Break`, `Continue`, a frame `Switch` of no case and flags of `Let`s, `AssignLocal`s and `If`s, so no row is needed); `throw` and `try` (INT-056, D-359; lowered since INT-056, D-370: `Throw` of any value TypeScript takes, whose back-end cast of a value that is no `Error` is I-286, and `Try` with one catch clause of the checker's `unknown`); binding patterns (INT-057, D-372; lowered since INT-057, D-373, as the statements upstream's `lower_patterns` makes of them, an object rest as `object_rest` builds it with `spread_mask_fields` and `spread_omitted_fields`, a parameter's in the prologue as `parameter_bindings` are); assignment patterns (INT-059, D-377; lowered since INT-059, D-378, as the same statements, each element written to its target with its receiver and key held first, as a value a `Sequence` of the held value and a block of the statements, and in a `for…of`'s head a block of the body, as a property or an element as a loop's head is); a pattern's computed keys and the reads its value decides (INT-060, D-377; lowered since INT-060, D-382: the key held first, the element it names read as `o[k]` reads it, and a read the value decides as `dispatch`'s chain over the held value, a `Site` whose receiver the pattern holds); casts and assertions (INT-023, D-398; lowered since INT-023, D-399: `as` and `<T>` as the contract's `Cast` of the checker's type of the cast, with `check` `None` where TypeScript's assignability proves it and the cast's type otherwise, which the back end tests the value against with the carriers an interface's runtime test names; a cast to the operand's own type and `satisfies` as the operand; a write through `!` as the write of what it asserts; no contract row is needed); a pattern's iteration and rests (INT-061, D-377; lowered since INT-061, D-387 to D-391: an array pattern of another iterable with something between its steps as the iterator's `next()` calls into an array of the steps' values, the iterator `iterator()` of the receiver's own interface or the prelude's `Iterable` as upstream's `for…of` desugar calls it; an object rest of a union or of a type parameter's value built by name as `{}` and viewed (a `Cast`), every run-time field copied; an object rest beside a computed key of no literal type copied entry by entry from `Object.entries` into a dictionary viewed as the rest's type; a defaulted read by index of a value that may be a primitive by `Number.isInteger` and `at`); a construct
signature and `new` (INT-030, D-242, row `construct-signatures`); `BigInt.fromString`
(INT-020); and a call of `Array#flat`, which the prelude declares generic
since SUB-2203 (`flat<A, D extends number>`), so that a call of it is a
call of a generic method of the global scope (lowered since INT-036, D-291),
where it lowered as a plain method before. No contract row is needed.

## 15. Drift, 3f7ba121 to 00c48549 (surveyed 2026-11-18)

`3f7ba121` is an ancestor of `00c48549` (2026-11-18, upstream main at the
start of INT-041, D-288): 12 commits, no merges, 4bc5a855 ("Release
v0.6.3") to 00c48549 (SUB-2380). Method as in §14: `git diff 3f7ba121
00c48549 -- crates/submilli-front-end`, one file (`typed_ast.rs`), 21 lines
added and none removed, each hunk read; the engine's side read where the
contract's documentation names it, and the commits' messages. The
workspace version is 0.6.3 (was 0.6.2; `submilli-wasm` stays 0.2.0),
`ARTIFACT_SCHEMA_VERSION` is 21 (was 19: "closure property state and
deletable match-array metadata change Wasm layouts",
`crates/submilli-build/src/artifact.rs`), and the `FrontEnd` trait, its
requests and results (`front_end.rs`) are unchanged.

**15.1 `DeleteField`** (0ac0ae4b, SUB-2379, #435; CD-009, approved, D-279).
`TypedExprKind::DeleteField { receiver: ExprId, name: Ident }`
(`typed_ast.rs:207`), CD-009's shape as written: `delete receiver.name`, or
`delete receiver["name"]` by a literal key. A front end writes it only where
TypeScript accepts the operand and the receiver's type declares `name`
optional; a dynamic key, an array element and an index signature's key are
no such node. The receiver is evaluated first, then its own property `name`
removed: a later read gives `undefined`, `in` is false unless an inherited
member remains, and `Object.keys`, a spread, `for…in` and `JSON.stringify`
leave it out. The node is of `Type::Boolean` and gives `true`; a script's
field is configurable, and a non-configurable built-in property reached
through an optional view throws `TypeError` (strict-mode JavaScript's).
The engine's own typechecker still rejects a source `delete`. The runtime's
side: `runtime/prelude/object/delete.rs` (new), the per-object record of
absent fields, a function's `length` configurable (`closure.rs`:
`length_deleted`, `native_length`), and a match array's `index`, `input` and
`groups` deletable (a flags field of the match box, `regex/mod.rs`). The
prelude gains the hidden value `ObjectConstructor##deleteField(object:
unknown, key: string): boolean`, codegen's.

**15.2 Forward captures** (00c48549, SUB-2380, #436; CD-014, approved,
D-287). No change to `submilli-front-end`: CD-014 is content. `capture`
binds a block's `Let` and `Const` before it walks the block
(`predeclare_block_bindings`, `typechecker/capture.rs`), so that a closure
resolves a name across its whole block, also to a local declared after the
closure is created, and such a binding is captured by a cell
(`capture_by_cell`, was `mutable`); the statements of a body's parameter
prologue (`TypedAst::parameter_default_prologues`) are walked before the
body's bindings, in a scope of their own. Codegen reserves the cells before
the closure is created (`function_emitter/binding_cells.rs`), and a read or
a write before the declaration has run throws `ReferenceError`. A `for`
loop's bindings get fresh cells before the first iteration too, apart from
any closure of the initializer (`desugar/for_loop.rs`: the per-iteration
rebox runs on every pass, only the update is skipped on the first). The
engine's own typechecker keeps its acceptance rules.

**15.3 Type arguments of a chained method call** (3ec08bf5, SUB-2092, #424).
`TypedChainPart::MethodCall` gains `type_args: Vec<Type>`
(`typed_ast.rs:384`): an optional call of a generic method (`r?.json<T>()`)
carries its type arguments, as `GenericMethodCall` does; empty for a
non-generic method.

**15.4 The prelude** (the declarations at the pin, regenerated). Two
values, neither a global of a program (`global_scope::render::global_values`
takes the prelude's constructor bindings and `PUBLIC_PRELUDE_VALUES` only,
so `xs.append(1)` and `Object.deleteField(o, "a")` are TS2339 and `append`
TS2304, as in TypeScript): `Array#append(arr: T[], v: T): void`, which
codegen calls for an index write at an array's length (fafcedaf, SUB-2339),
and `ObjectConstructor##deleteField` (15.1). The standard library's
`submilli:http` changes the documentation of `Response#json` only (a type
with `fromJson`, such as a direct Temporal type, constructs its value;
3ec08bf5). The host packages' declarations are unchanged.

**15.5 Back end.** The re-run of the parity crate's ledger (D-190): the
defects SUB-1832 (a method called through an interface an array carries,
0aad43af), SUB-2263 (a built-in in an object-typed slot, 6ec3e692),
SUB-2339 (an index write at the length, fafcedaf), SUB-2341 (a member of a
union of built-ins read by name, 0ec59ec1), SUB-2359, SUB-2362, SUB-2364 and
SUB-2375 (0fb03577), SUB-2360 (a match array's field through a type
parameter), SUB-2361 (an array intersection held in a field) and SUB-2366
(an array at a refined type parameter) are fixed at the pin; SUB-2114 for a
constructor at a property or method interface (416ab10d; `console` at a
method interface stays), and SUB-2357 for a field of a script's interface
in an intersection with an array (script 267; a write by name onto an
array, scripts 253 and 334, now throws `TypeError: Cannot set property
'<name>' of a built-in value`, where it stopped with `cast failure`). A host
writer at a method interface (SUB-664) throws `TypeError: Cannot read
property 'close' of this value by name`, where it stopped with `cast
failure`. No new failure.

**Effect on this repository** (D-289). INT-041 moves the git dependency to
the pin; the build needs no change (no tree of the lowering holds a
`TypedChainPart::MethodCall`, INT-023's, INT-062's since D-398, and the validator refuses a
`DeleteField` as a kind the lowering does not produce; INT-035 lowers
`delete` to it since, D-310). What stayed `not-lowered`: `delete` (INT-035), a
closure's use of a local declared after it (INT-040), and an optional chain
(INT-023, INT-062 since D-398; INT-062 lowers it with no `OptionalChain`, D-403). INT-040 (D-312) lowers the second: a closure's `LocalRef`,
`AssignLocal` or `PostfixTarget::Local` names a local of a block around it
declared after it, which 15.2's predeclaration resolves, and a nested
function's closure is assigned when its block starts; only a nested
function that reads an enum of its block declared after it still waits for
the enum (the contract has no variable of an enum, EXT-001). The lowering wrote no parameter prologue then (it refused every
parameter with an initializer), so 15.2's predeclaration changed no tree
it wrote. No contract row is needed. Since INT-037 (D-305) it writes the
prologue as upstream does, and a closure of an earlier default that reads
a later parameter before its initialization throws the back end's
`ReferenceError` (parity `380_parameter_read_before_initialization.ts`).

## 16. Drift, 00c48549 to fe70ef28 (surveyed 2026-11-20)

`00c48549` is an ancestor of `fe70ef28` (2026-11-19, upstream main at the
start of INT-043, D-308): 8 commits, no merges, e79816e1 (`submilli:llm`
files) to fe70ef28 (#440). Method as in §15: `git diff 00c48549 fe70ef28
-- crates/submilli-front-end`, three files (`README.md`, `syntax.rs`,
`package_declaration.rs`), 22 lines added and 2 removed, each hunk read;
the engine's side read where the commits touch codegen, the run time, the
capability graph and the rules, and the commits' messages. The workspace
version is 0.6.4 (was 0.6.3), `ARTIFACT_SCHEMA_VERSION` is 22 (was 21,
`crates/submilli-build/src/artifact.rs`), and the `FrontEnd` trait, its
requests and results (`front_end.rs`) and `typed_ast.rs` are unchanged.

**16.1 `Visibility::Protected`** (91b15f41, SUB-2392, #437; CD-006,
approved, D-299). `Visibility` (`syntax.rs:83`) gains `Protected`: TypeScript's
`protected` for a front end, which enforces the access rules inside the
class and its subclasses, other packages' too; the same storage, dispatch
and enumeration as `Public` in the engine. It reaches `PackageDeclaration`'s
field `visibility`, `method_visibility`, `static_visibility` and
`constructor_visibility` (whose documentation adds: a `protected`
constructor may be called within the class and its subclasses, and the
class extended across packages), and the `TypedAst`'s class members. The
engine renders it `protected` in a package's `.d.ts` and docs (a `private`
constructor renders as `protected constructor()` there, as before), and its
own front end still rejects `protected` in source. `TypeKind::Class.
constructor`'s documentation now reads "Effective constructor parameter
signature, including inherited parameters": no shape change.

**16.2 Construction through a live value** (5014b100, SUB-2394, #439;
CD-015, approved, D-303). No change to `submilli-front-end`: CD-015 is
content. A `MethodCall` of `submilli:prelude#Object`'s
`Member::ConstructSignature` on a receiver that is no static value binding
constructs through the receiver's own construct signature: the run time's
`construct_token` (`runtime/prelude/member.rs`) takes the interface the
value's constructor tag names (`live_constructor_interface`), and a value
with none (a closure, `null`, an instance) keeps `Object`, whose missing
construct signature throws `TypeError` after the arguments are evaluated.
The capability graph takes such a call as an unresolved edge ("dynamic
constructor target", `authority.rs`, `member_call`), the twin of
`call_signature_call`. Codegen fails internally on `Object`'s construct
signature on a static binding read (`emit_method_call_at`: "a static
constructor binding requires its declared construct interface"): a front
end writes the binding's own interface there. A call of no arguments
through a signature with no function of its own no longer evaluates its
`authored_arguments` apart (`emit_method_call_with_receiver_on_stack`):
the live call evaluates them. A static value's tag keeps
its namespace path (`static_value_tag`: `Temporal.Duration` prints as
`function Duration() { [native code] }`).

**16.3 The back end for alternate front ends** (fe70ef28, #440, naming
SUB-2342, SUB-2358, SUB-2363, SUB-2378 and SUB-2396). A tuple's `length`
written through `Array`'s setter (`host_property_iface` takes a tuple, the
value coerced to the setter's slot); `a && b` whose type is `b`'s, with a
left operand of a type parameter's intersection with a primitive that may
be falsy (`T & false`, `T & number`), kept in wide storage
(`seed_logical_storage`, `codegen/runtime_values/flow.rs`); a concatenation
of a template literal type concatenated as a string (`is_string_shaped`);
a placeholder closure's parameters left out of the flow
(`connect_closures`). For SUB-2342 a new rule of the engine's
(`typechecker/rules/array_writes.rs`, run on every tree, and the engine's
own inference) rejects a write of any name but `length` on an array, a
tuple or a union of arrays: "cannot assign to named property `<name>` on
an array" (help "use a separate object to store named properties"), where
TypeScript accepts the write of a method (`xs.push = f`) and JavaScript
stores an own property (row `array-method-write`, I-155: still upstream's
defect, D-190).

**16.4 The declarations** (regenerated at the pin). The prelude and the
host packages are unchanged. The standard library: `submilli:llm` gains
the interface `Prompt { readonly prompt: string; readonly files?:
string[] }` (e79816e1); `call` and `text` take `files?: string[]` third
(`text`'s third parameter was `schema?: string`), and `texts` and `batch`
take `(string | Prompt)[]` (`texts` no longer takes `schema`);
`submilli:git`'s `Repository#log` options gain `path?` and `ref?`, and
`Repository#ls(ref, path = "")` is new (eb426cc6, SUB-2399); `submilli:fs`
changes the documentation of five functions only (a capability binding of
`recursive` now names its type). A program sees these as TypeScript sees
the rendered declarations; the global scope's entries are 284 (was 283:
`Prompt`).

**16.5 Back end, the ledger** (D-190). The re-run of the parity crate's
ledger: SUB-2358 (script 256), SUB-2363 (289, 299), SUB-2378 (321) and
SUB-2396 (384) are fixed at the pin; SUB-2342 (236) now fails in the
engine's rules (16.3) where its module did not load. 289 and 299, out of
the ledger, are programs of row `and-falsy-operand` (O-129: the pin types
the `&&` without the left operand's falsy value) that run as JavaScript,
named so in the parity crate's `causes` test. No new failure.

**Effect on this repository** (D-309). INT-043 moves the git dependency to
the pin; the build needs no change. The `.d.ts` renderer writes a
`protected` member of a caller's class as `protected` (it wrote every
member that is not public as `private`, which would have kept a subclass
of the script from a protected member). The lowering writes a `new` of a
value of a union of constructor types as 16.2's `MethodCall` (CD-015
`Implemented`), and each signature of a caller's overloaded method with
its modifiers (`static`, the visibility: a base defect found by the
review, round 1). No contract row is needed.

## 17. Drift, fe70ef28 to 15a099b1 (surveyed 2026-11-21)

`fe70ef28` is an ancestor of `15a099b1` (2026-11-20, upstream main at the
start of INT-045, D-340): 4 commits, no merges, 55203c82 (SUB-2405, #444),
7e3563dc (#443), 8502faea (#445) and 15a099b1 (SUB-2417, #447). Method as
in §16: `git diff fe70ef28 15a099b1 -- crates/submilli-front-end`, one file
(`typed_ast.rs`), 24 lines added, read whole; the engine's side read where
the commits touch codegen, the run time, `capture`, the tree's height and
the rules, and the commits' messages. The workspace version stays 0.6.4,
`ARTIFACT_SCHEMA_VERSION` stays 22, and the `FrontEnd` trait, its requests
and results and `PackageDeclaration` are unchanged.

**17.1 `TypedExprKind::TemplateObject`** (15a099b1, SUB-2417, #447; CD-016,
approved, D-320). `TemplateObject { cooked: Vec<Option<String>>, raw:
Vec<String> }` (`typed_ast.rs:32-55`): the template object of one tagged
template site, the first argument of the call node its tag takes, the
substitutions after it. Its elements are `cooked` (`None` is `undefined`),
its property `raw` the array of `raw` (each part's source text, escapes
unprocessed, line terminators normalized to `\n`); both arrays frozen, a
write throwing `TypeError`; `raw` non-enumerable, non-writable and
non-configurable; `cooked.len() == raw.len()`, one more than the
substitutions; the strings encoded as `String`'s (`literal_units`'s marker
for a lone surrogate); `TypedExpr.ty` is `readonly string[]`. Every
evaluation of one node gives the same object, and two nodes two objects:
codegen gives each node a global that its first evaluation fills
(`codegen/template_objects.rs`), the object a `$FrozenArray` whose stores
are guarded (`emit_write_guard`) and whose host mutators check it
(`runtime/array_storage.rs`, `FROZEN_ARRAY_WRITE`); `capture` and the
tree's height take it as a leaf. The engine's own typechecker does not
produce it, and its parser still takes no tagged template. The variant is
unconditional: upstream built no Cargo feature of `submilli-front-end` for
it (CD-016's alternative), so the gate of O-55's feature
`tagged-templates` is this compiler's alone (PRF-001).

**17.2 The engine's own front end** (7e3563dc, #443; 8502faea, #445). An
import that combines a namespace and named specifiers
(`ImportKind::NamespaceAndNamed`, `crates/interpreter/src/ast.rs`, the
engine's AST, not the contract's), and a run-time check of a type guard
whose body narrows its parameter only to `object` (`typechecker/infer/
type_predicate.rs`). Both are the engine's parser and inference, which no
tree of this compiler passes through: no change to the contract.

**17.3 The declarations** (regenerated at the pin; 55203c82, SUB-2405).
The prelude, the host packages and every standard-library package but
`submilli:git` are byte-equal. `submilli:git`'s `Repository` changes its
documentation only: each method's doc names the capability it needs
(`git.open`, `git.read`, `git.write`; `DocComment.capabilities`, one entry
each) and the class's and `open`'s summaries say what a denial reveals.
No type, member or signature changes; the global scope's entries stay
284.

**17.4 Back end, the ledger** (D-190). The re-run of the parity crate at
the pin: every script and caller case as before, the ledger unchanged (no
entry fixed, none failing otherwise), no new failure.

**Effect on this repository** (D-341). INT-045 moves the git dependency to
the pin; the build needs no change (no match of the lowering's names
every `TypedExprKind`). The lowering writes a tagged template
as the call of its tag with 17.1's `TemplateObject` first (CD-016
`Implemented`; `lowering/templates.rs`), and the validator holds its form
and one node a site. No contract row is needed.

## 18. Drift, 15a099b1 to e8c43808 (surveyed 2026-11-24)

`15a099b1` is an ancestor of `e8c43808` (2026-11-23, upstream main at the
start of INT-024, D-302, D-413): 5 commits, no merges, b714d8e0 (SUB-2425,
#450), 51740ea5 (SUB-2445, #451), 70e4a077 (SUB-2439, #452), 41282392
(SUB-2446, SUB-2447, #453) and e8c43808 (SUB-2287, #454). Method as in
§17: `git diff 15a099b1 e8c43808 -- crates/submilli-front-end` is empty;
the engine's side read where the commits touch codegen, inference, the
packages' declarations and the standard library, and the commits'
messages. The workspace version stays 0.6.4, `ARTIFACT_SCHEMA_VERSION`
stays 22, and the `FrontEnd` trait, its requests and results, `TypedAst`,
`Type` and `PackageDeclaration` are unchanged.

**18.1 The contract crate.** No change: no type, variant, field or
function of `submilli-front-end` is added, removed or changed.

**18.2 The engine's own front end** (51740ea5, #451; 41282392, #453;
e8c43808, #454). The engine's documentation view keeps a type predicate
(`docs_view.rs`, `packages.rs`), its inference keeps an enum member's and a
callable's type in a guard's complement and a package's declarations
(`typechecker/infer/assignable.rs`, `type_predicate.rs`, `packages.rs`),
and its parser and records take a function type alias as an interface's
base, whose call signature the interface inherits
(`typechecker/infer/records.rs`; a generic one is an error there). These
are the engine's parser and inference, which no tree of this compiler
passes through.

**18.3 The declarations** (regenerated at the pin; b714d8e0, SUB-2425).
The prelude, the host packages and every standard-library package but
`submilli:git` are byte-equal. `submilli:git`'s `Repository#commit` takes
an optional second parameter `options?: { allowEmpty?: boolean }` (the
default `undefined`), and its documentation says that a commit with no
staged changes is refused unless `allowEmpty` is `true`. The global
scope's entries stay 284. The curated package `@submilli/zendesk`
(70e4a077) is no standard-library package and not in the declarations.

**18.4 Back end, the ledger** (D-190). The re-run of the parity crate at
the pin: SUB-2287 is fixed (`codegen/recursive_validators.rs` gives a
function type base no data fields), so parity
`167_interface_base_function_alias.ts` runs as it states (`14`) and leaves
the ledger, row `function-type-base` is restated as fixed and its
upstream note (I-129) removed; every other script and caller case runs
as before, with no new failure.

**Effect on this repository** (D-413). INT-024 moves the git dependency to
the pin; the build and the lowering need no change. No contract row is
needed.

## 19. Drift, e8c43808 to d9907470 (surveyed 2026-11-25)

`e8c43808` is an ancestor of `d9907470` (2026-11-25, upstream main at the
start of INT-054, D-430, D-433): 3 commits, no merges, 85407f5c
(SUB-2441, #455), 7ca22b97 (SUB-2472, #456) and d9907470 (SUB-2480,
#457). Method as in §17: `git diff e8c43808 d9907470 --
crates/submilli-front-end`, the engine's side read where the commits touch
codegen, capture, inference and the durable file system, and the commits'
messages. The workspace version stays 0.6.4, `ARTIFACT_SCHEMA_VERSION`
stays 22, and the `FrontEnd` trait, its requests and results, `Type` and
`PackageDeclaration` are unchanged.

**19.1 The contract crate** (`crates/submilli-front-end/src/typed_ast.rs`).

- `TypedExprKind::CallClosure` gains `receiver: Option<ExprId>` (85407f5c,
  SUB-2441, CD-020 (b)): "Explicit `this`, evaluated after the callee and
  before the arguments. When absent, a property-reference callee supplies
  its own receiver." Codegen evaluates the callee, then the receiver into
  a boxed local (an explicit `null` kept as a bound null,
  `codegen/this_binding.rs`), then the arguments, and calls with the
  receiver as `this`; with none, `emit_callee` reads the receiver of a
  `FieldAccess`, `IndexAccess` or `InterfacePropertyAccess` callee through
  `Cast`, `NonNullAssert` and `InstantiateFunction`
  (`codegen/function_emitter/expr.rs`, `reference_expression`), and of no
  other callee (a `LocalRef` of a held function, a `Narrowed` read).
- `TypedExprKind::SuperGet { owner, name }` and `TypedStmtKind::SuperSet
  { owner, name, value }` (d9907470, SUB-2480, CD-021 (a), (b)): a direct
  call of the getter or setter body of `owner`, the nearest class of the
  base chain that declares the half, skipping vtable dispatch; front ends
  write them directly and lower compound writes as a `SuperGet`, the
  operation and a `SuperSet`. `SuperMethodCall`'s `owner` may name a
  built-in prototype of the global scope for `toString`
  (`submilli:prelude#Error`, a built-in `Error` subclass, or
  `submilli:prelude#Object`; CD-021 (c)).

**19.2 The engine** (85407f5c, 7ca22b97, d9907470). Capture, the
analysis passes, desugaring and the validators take the new field and
nodes (`typechecker/capture.rs`, `codegen/analysis.rs`, `tree_height.rs`);
the engine's own front end writes `receiver: None` and never the new
nodes. The durable file system creates a directory's missing parents
(SUB-2472, `submilli-durable`), which no declaration changes.

**19.3 The declarations** (regenerated at the pin): byte-equal; the
global scope's entries stay 284.

**19.4 Back end, the ledger** (D-190). The re-run of the parity crate at
the pin: every listed script fails as recorded and every other runs as
it states. Beyond the ledger, I-271's program (a) (a built-in method an
array holds at an object type, called as the field's function) now runs
as JavaScript (`6o`, parity `624_builtin_method_as_field.ts`); its
program (b) (the same through a script's interface method) still throws
`TypeError: Invalid method argument` (SUB-2452, parity
`625_builtin_method_at_an_interface.ts`, in the ledger), as does
`Array#push` held at an object type and called as the field's function
(parity `627_builtin_push_as_field.ts`, in the ledger).

**Effect on this repository** (D-433). INT-054 moves the git dependency
to the pin. The lowering sets `CallClosure.receiver` where it holds a
callee it read off a receiver and calls it later (CD-020 (b),
`Implemented`): a dispatched group's held field function
(`dispatch`, I-271) and a call's `?.` of a member (`chains`); every
other `CallClosure` passes none, its callee being the property's read
or a value no receiver goes with. The validator walks the receiver as a
value and rejects `SuperGet` and `SuperSet`, which INT-070 lowers
(CD-021). No contract row is needed.

## 20. Drift, d9907470 to a9c910fb (surveyed 2026-11-26)

`d9907470` is an ancestor of `a9c910fb` (2026-11-25, upstream main at the
start of INT-070), four commits: baa132c3 (SUB-2481, #458), 7a6f80cb
(SUB-2337, #459), bd0baceb (SUB-2497, #461) and a9c910fb (SUB-2482,
#462). Method as in §17: `git diff d9907470 a9c910fb --
crates/submilli-front-end` and the engine's commits read for what they
change of the contract's meaning.

**20.1 The contract crate.**

- `TypedClassField.over_prototype: bool` and `FieldSig.over_prototype:
  bool` (`#[serde(default, skip_serializing_if = "Not::not")]` on the
  latter; baa132c3, SUB-2481, CD-022): a field that shadows a method or
  an accessor a class of its inheritance chain declares. Codegen also
  derives it from the layout (`codegen/classes.rs`: `slot.over_prototype
  |= f.over_prototype || shadows_parent`), so the flag is a fact a
  consumer across packages reads (`codegen/imported_classes.rs`).
- `TypedClassField.abstract_property: bool` and
  `FieldSig.abstract_property: bool` (a9c910fb, SUB-2482, CD-023): an
  abstract property, which emits no storage; an instance has no own
  property until a subclass defines it (its slot "starts absent",
  `FieldLayout::starts_absent`), a subclass's field defines it at that
  subclass's initialization point, and a subclass's accessor implements
  it (the prototype's accessor is found).
- `FileId::HUMAN` (`u32::MAX - 28`, `submilli:human`; 7a6f80cb,
  SUB-2337), with `FIRST_RESERVED` moved to it; `COMPILER` keeps its
  value. This compiler names no reserved file id but `COMPILER` and
  `PRELUDE`.

**20.2 The engine.** Codegen reads an instance's own property of a
method's or an accessor's name before the prototype's (`field_lookup.rs`,
`function_emitter/expr.rs`), an `AssignField` of a method's name creates
or replaces the receiver's own property (`runtime/prelude/object/`), the
enumeration, `in` and `Object.hasOwn` see it, and a class that declares
one half of an accessor no longer inherits the base's other half
(baa132c3, CD-022 (2), (3)); its front end lifts the cross-kind rule for
a field over a method or an accessor. Codegen leaves an abstract
property's slot absent and checks a narrowed abstract property's
implementations (`field_guards.rs`, `type_nullish.rs`; a9c910fb). The
engine's own front end writes both flags `false` and never an abstract
property. `submilli:human`'s `ask` is a durable effect (SUB-2337);
SUB-2497 changes the server's idempotent executes alone.

**20.3 The declarations** (regenerated at the pin): the new module
`submilli:human` (`ask` and its eight types, `07-submilli-human.json`;
the later modules' files renumbered, byte-equal) and the prelude's class
`NoAnswerError` (`extends Error`, field `reason`); the global scope's
entries 284 → 296.

**20.4 Back end, the ledger** (D-190). The re-run of the parity crate at
the pin: two listed scripts run as JavaScript and leave the ledger,
`291_error_spread.ts` (SUB-2365, row `error-spread`: a spread of an
`Error` copies no field) and `651_class_union_pattern.ts` (SUB-2500, row
`class-union-pattern`: a write by name of a union of a class's instance
and an array); every other listed script fails as recorded and every
other runs as it states.

**Effect on this repository** (D-451). INT-070 moves the git dependency
to the pin and lowers CD-021 to CD-023 (`Implemented`): `super.x` of a
base's accessor read (`SuperGet`), written (`SuperSet`, and a compound,
an update, a logical write, a value used, a pattern's or a loop's target
as `member_writes` writes any target), and called (the call of the
getter's value); `super.toString()` through a base of the global scope
(`SuperMethodCall` of the first such class, `Error` or a prelude class
extending it); a field over a base's method
(`over_prototype`, set where a class of the chain declares the name as a
method or an accessor, on the tree's field and the entry's `FieldSig`);
a write of a method's name, or of a member every object has, on an
instance (`AssignField`, the instance's own property; `super.m = f` on
`this`); an abstract property (`abstract_property`, no initializer) and
an accessor over one. The validator holds `SuperGet` and `SuperSet` to
the nearest base whose prototype has the name and declares the half, a
global base's `SuperMethodCall` to `toString()`, an abstract property to
no storage, and `over_prototype` to the chain of the tree's classes. The
renderer writes a caller's abstract property `abstract`, its class
`abstract` (the pin's TS1253 otherwise). No contract row is needed.

## 21. Drift, a9c910fb to 465e9495 (surveyed 2026-12-04)

`a9c910fb` is an ancestor of `465e9495` (2026-12-02, "Release v0.6.5"),
27 commits; five change the contract crate: bd257d48 (SUB-2494, #463),
ad2cad55 (SUB-2529, #468), 41f1fe8f (#473), 041ff024 (SUB-2501,
SUB-2508, #483) and 12954eb7 (SUB-2533, #474). Upstream main had moved
past it by INT-091's start (SUB-489's classes of the global scope and the
rows after it, INT-123, D-689). Method as in §17: `git diff a9c910fb
465e9495 -- crates/submilli-front-end` and the engine's commits read for
what they change of the contract's meaning.

**21.1 The contract crate.**

- `TupleType.variadic: Option<Variadic>` with `Variadic { at: usize, ty:
  Box<Type> }` (`#[serde(default, skip_serializing_if =
  "Option::is_none")]`; ad2cad55, SUB-2529, CD-032): the element at `at`
  is a spread of `ty` (a type parameter, an array or a tuple), the
  elements from `at` on the suffix, each required. Helpers:
  `is_variadic`, `fixed_prefix_len`, `suffix_len`, `has_suffix`,
  `required_prefix_len`, `is_optional_prefix`, `fixed_element`,
  `element_at`, `all_types`, `element_union`, `variadic_read_type`,
  `normalize` (TypeScript's `createNormalizedTupleType`: a tuple or an
  array spread in place, a union distributed) and `map`; `required_len`
  counts every element where a suffix follows. `type_size::
  substitute_type_vars` normalizes each tuple it writes and
  `normalize_tuple` does so within a `TypeBudget`. Rendered `[A, ...U,
  B]`. `runtime_type_is_testable` takes a variadic tuple only where its
  `ty` is an array.
- `ValueKind::Function.overloads: Vec<MethodOverload>` (serde default and
  skip; bd257d48, SUB-2494) and `ValueKind::function_signatures()` (its
  own signature, then the overloads), as `MethodSig::signatures`;
  `submilli:human`'s `ask(questions: Question[], options?)` is the first.
- `SuperMethodCall.type_args: Vec<Type>` (041ff024, SUB-2501, CD-026) and
  `Type::Conditional.infer_constraints: Vec<Option<Type>>` (041ff024,
  SUB-2508, CD-031), each `infers`' constraint by position.
- `TypedAst.rest_packed_calls` (41f1fe8f): the spans of the calls whose
  rest arguments upstream's front end packs (`record_rest_packed_call`),
  which codegen's `unwrap_adapters` reads for a shape interface's method
  call. This compiler writes none (its packed arrays are its own
  `ArrayLiteral`s and `TupleLiteral`s, as before).
- `FileId::WS` (`u32::MAX - 29`, `submilli:ws`; 12954eb7), with
  `FIRST_RESERVED` moved to it.

**21.2 The engine.** #473 fixes SUB-2432 (the packing adapter by the
rest flags), SUB-2436 (a function of trailing optional parameters at a
type of fewer), SUB-2456 (`Iterable#iterator` dispatched over a value of
no one iterator interface), SUB-2459 (`case null` of an unboxed
discriminant), SUB-2484 (`in` and `JSON.stringify` of a `private` field)
and SUB-2452 (a built-in method called as a field's function); 2deb070f
SUB-2488 (an override of more parameters). Codegen reads a variadic
tuple as an array (`(ref $Array)`), an index past the fixed prefix of
`element_at`'s type.

**21.3 The declarations** (regenerated at the pin): the new module
`submilli:ws` (`exchange` and five types, three aliases with their alias
namespaces, `15-submilli-ws.json`), `submilli:human`'s `Answers`,
`AnswerValue`, `ChoiceAnswerValue`, `TextAnswerValue` and `ask`'s
overload, `submilli:code` and `submilli:git` changes; the prelude is
unchanged. The global scope's entries 296 → 310.

**21.4 Back end, the ledger** (D-190). The re-run of the parity crate
at the pin: `535`, `625`, `627`, `670` and `671` run as JavaScript and
leave the ledger (SUB-2452, SUB-2456), `385` fails later (SUB-2115, its
entry restated); the scripts that waited for an issue's id (D-219) run
as they state with no entry: `855` (SUB-2484), `856` (SUB-2488), `857`
(SUB-2432), `858` (SUB-2436) and `859` (SUB-2459).

**Effect on this repository** (D-689 to D-692). INT-091 moves the git
dependencies to the pin (and `smallvec` to `=1.15.2`, which the engine's
`submilli-gix` needs), writes the new fields where it builds their
structs (none of a variadic tuple, an overload, a super call's type
argument or an infer constraint but where INT-091 lowers them), lowers
CD-032 (`Implemented`): a tuple of one variadic element of a type
parameter with required elements after it, its values, calls of a rest
parameter of its type and its rendering; renders a package function's
overloads and binds a call by the one TypeScript resolved. The
validator rejected a `SuperMethodCall` with type arguments until
INT-071 lowered them (CD-026 `Implemented`, D-734: the call's resolved
type arguments, checked against the method's type parameters) and checks a constrained `infer`'s constraint in its scope; the renderer
failed on one until INT-079 (D-1308), which writes it. Two variadic elements and an optional element
after one have no form (CD-034, rejected for now, D-728; EXT-001).

## 22. Drift, 465e9495 to 4df3e80e (surveyed 2026-12-05)

`465e9495` is an ancestor of `4df3e80e` (2026-12-05, "Tighten prose in
server and application docs", upstream main at INT-123's start), 12
commits; six change the contract crate or what it means: 32bb47b2
(SUB-489, #493), 777f94f5 (SUB-2580, SUB-2592, #495), d0e9a4e7
(SUB-2581, #496), 492c5720 (SUB-2503, #497, CD-028), 73b0d4d5
(SUB-2507, #500, CD-030) and b5e01f80 (SUB-2582, #504); the others are
documentation, a curated package and a build key. Method as in §17:
`git diff 465e9495 4df3e80e -- crates/submilli-front-end` and the
engine's commits read for what they change of the contract's meaning.

**22.1 The contract crate.**

- `TypedExprKind::ClassValue { class: MangledName }` (32bb47b2,
  SUB-2590): a class read as a value (`const M: unknown = Map`), which
  behaves as JavaScript's constructor function; `new v(…)` through it is
  a `MethodCall` of `Member::ConstructSignature`. Its field guards are
  recorded under `ClassRef C []`. This compiler writes it for a class
  of the global scope read where the place's type is not the class's
  constructor type (`const s: unknown = Set`, `x === Map`, an argument
  of an `unknown` parameter; INT-071, D-730), typed `unknown`; a place of
  the type `typeof Map` stays row `construct-signatures`' refusal (O-64).
- Private names (492c5720, SUB-2503, CD-028): `private_name:
  Option<MangledName>` on `FieldAccess`, `AssignField`, `MethodCall`,
  `GenericMethodCall` and `PostfixTarget::Field` (the class that
  declares the name), `private_name: bool` on `TypedClassField`,
  `TypedClassMethod`, `TypedClassAccessor`'s halves, `FieldSig`,
  `MethodSig` and `AccessorSig`, with `TypedClassDecl`'s documentation of
  what a private name means; `PackageDeclaration` keys a private member
  with its `#` and `has_private_names()`; a package declaration renders
  `#private;` for them. This compiler writes them since INT-130 (D-744
  to D-747): each private member flagged, each access naming its
  declaring class, a receiver of another type viewed as that class, the
  brand check as `InstanceOf` (or `o === C` through `ClassValue` of a
  private static), and an auto-accessor's storage as a private field.
- Abstract members (73b0d4d5, SUB-2507, CD-030): `abstract_member: bool`
  on `TypedClassMethod`, `TypedClassAccessor`'s halves, `MethodSig` and
  `AccessorSig` (serde default: an older declaration reads as concrete);
  an abstract member defines nothing on the prototype. This compiler
  writes `true` for an abstract method or accessor half, with an empty
  body, in the tree and in a package's declaration, and lowers a field
  or a parameter property over one as the instance's own property
  (INT-071, D-733, CD-030 `Implemented`; `false` until then), and renders a caller's or the prelude's
  `abstract` member as TypeScript declares it.
- Internal slots (777f94f5, SUB-2592): `is_internal_slot(owner, name,
  field)` and `is_internal_slot_name`: a `private` field `[[Name]]` of a
  class Submilli declares (`mangle::is_builtin`) is no part of the
  class's TypeScript surface. `mangle::is_prelude_symbol` and
  `is_builtin_name`; `Type::prelude_class`; `type_rendering` writes
  `Readonly<Map<…>>` for a read-only class reference as for an
  interface's.
- `InterfaceCarrier::RegExp` and the `Temporal*` carriers now name the
  class (the same test as `instanceof`); a front end tests a class with
  `InstanceOf`, not through an interface's carriers.

**22.2 The engine.** `Map` and `Set` are classes whose state is an
internal slot (`[[MapData]]`, `[[SetData]]`), so `instanceof` tests
them, a script may extend them and host-built instances are class
instances; `RegExp` (its matcher slot; `test` and `exec` vtable slots;
`source`, `flags` and `lastIndex` accessors), the eight `Temporal` types
and `TextEncoder` and `TextDecoder` likewise, each beside its
`*Constructor` value, which keeps `RegExp(…)` without `new` and the
statics. `Console` stays an interface (TypeScript's lib), now of the
vtable, and `console` a real object whose `log` is a closure, so a front
end reads `console.log` as a value and a spread copies it (SUB-2496); a
write to `console`, or over a built-in class's method, throws a
`TypeError`. A typed read, write and `++` of a built-in class's
accessor call its vtable slot. A cast to `Map<K, V>` or `Set<T>` tests
the entries (`emit_map_carrier_test`). A call that packs rest arguments
into a vtable rest closure (`console.log(a, b)`) must be listed in
`TypedAst.rest_packed_calls` (41f1fe8f's table, §21.1) or codegen packs
them twice.

**22.3 The declarations** (regenerated at the pin): the prelude's `Map`
and `Set` are classes with no value and no constructor interface (the
values `Map` and `Set`, `MapConstructor` and `SetConstructor` are gone);
`RegExp`, `TextEncoder`, `TextDecoder` and `Temporal.*` are classes
beside their `*Constructor` values; `Console` is of the vtable.
`submilli:http`, `submilli:url` and `submilli:ws` name `Map` as a class
(`Headers`). The global scope's entries 310 → 306.

**Effect on this repository** (D-702 to D-708). INT-123 moves the git
dependencies to the pin and writes the new fields where it builds their
structs. The global scope renders a class beside a value of its name as
TypeScript's library does (an interface of the instance's public members
beside `declare var`), an abstract member as `abstract` and private
names as `#private;`, without the internal slots (D-703). The lowering
reads a built-in class's members as a class's (its accessors by
`FieldAccess`, its methods through the class, a union of classes by
`instanceof`), records `rest_packed_calls` at every call that packs a
rest parameter (D-704), reads `console.log` off any value of `Console`
by name (D-705), and reads a built-in class's method that is only tested
as the unbound function that throws (D-706). `instanceof` of a built-in
class, a script class extending one and a class read as a value
(`ClassValue`) were planned refusals (D-707) until INT-071 lowered them
(D-730 to D-732: `InstanceOf` of the prelude's class, `ClassExtends` of
it with the constructor, methods and accessors reached through `super`,
and `ClassValue`). The
ledger at the pin is §22.4's.

**22.4 The ledger at the pin.** Three entries left it, their scripts now
running as JavaScript: `629_console_spread.ts` (SUB-2496, by SUB-2582:
`console`'s `log` is a closure a spread copies) and `callers/console at a
method interface` and `callers/console through a bound and a parameter`
(SUB-2114: `Console` is of the vtable, so `console` at a caller's
`Logger` is called by name). None was added: I-582 (a field read off a
host call whose declaration types its result by a bare alias reference,
row `alias-reference-field`) is upstream's, its parity script waiting for
the issue's id (D-219, D-708). Two scripts changed with the declarations,
not with the back end: `387_new_of_union_values.ts` lost checks 18 and 19
(`new c<string, number>()` of a `typeof Map | typeof TextEncoder`: `Map`
has no constructor value, and `typeof Map` is a class's constructor
type, row `construct-signatures`), and `552_casts_of_named_values.ts`'s
check 8 casts `RegExp` to `RegExpConstructor` where it cast `Map` to the
gone `MapConstructor`. Two were added: `868_built_in_classes_read_as_classes.ts`
(the built-in classes' members, casts, keyed reads, unions and `new` of
the class form) and `869_console_log_values.ts` (`console.log` and a
`Console` value's `log` read as values and called, D-705), both passing,
and, after review round 1, `871_built_in_classes_at_type_parameters_and_unions.ts`
(a method of a union of `RegExp`, `TextEncoder` or a `Temporal` type and
a script interface; an accessor off a value of a type parameter bounded
by a built-in class; a tested method by a key that is no literal;
`Console | Logger`'s `log`), and after round 2
`873_aliases_and_views_of_built_in_classes_in_unions.ts` (an alias of
`Map` or `Query` and the read-only views beside the class or another
object type), and after round 3
`876_type_parameters_beside_their_bounds_class.ts` (a type parameter's
value beside its bound's class) and
`877_keys_of_type_parameters_beside_their_bounds_class.ts` (its element
by a key of several names), and after round 5
`878_computed_keys_off_generic_intersections_with_classes.ts` (a
pattern's computed key off `T & RegExp` and `T & D`, and the element of
a `T & Set<number>`), and after round 6
`880_generic_keys_of_built_in_classes.ts` (an element by a key of a type
parameter off `RegExp`, `Temporal.Duration` and the read-only views,
and a method by such a key called or tested, round 7), and after round 8
`882_this_and_keyed_writes_of_built_in_classes.ts` (a `this` narrowed
to `RegExp` or `TextEncoder`; its write by a key of several names off
a type parameter bounded by `RegExp`, TS2540 under a directive, was
removed by PRF-002, which reports that error). Five upstream
defects wait for their issues' ids (D-219):
I-592 (`===` of two `Temporal` objects compares their values, row
`temporal-identity`), I-595 (an interface extending `ReadonlyMap` is
rejected by codegen, row `readonly-class-base`, a regression of the back
end at the pin), I-596 (`JSON.stringify` of a `Set` throws, as at the
base, row `json-stringify-collections`) and I-602 (`c.log` of a `C |
Console` is rejected by codegen, row `console-union-dispatch`, a
regression of the back end at the pin) and I-603 (a built-in class's
method written throws, as at the base, row
`builtin-class-method-write`). Every other entry fails as before.

**22.5 Changes toward TypeScript.** The classes make some programs the
base refused, or ran unlike JavaScript, behave as TypeScript and
JavaScript do: `new Temporal.PlainTime(10, 20)` (TS2351 at the base: the
constructor interface had no construct signature) and `x instanceof
Temporal.PlainDate` (TS2359 at the base) type check (the second is a
planned refusal of the lowering until INT-071, D-730); `const { log } = console`
lowers; `new TextEncoder()` at a script's `interface Encodes { encode(…) }`
runs (the base's back end threw); `forEach` of a `Set<number> |
number[]` and `add` of a `Temporal.PlainDate | Temporal.PlainDateTime`
lower, dispatched by the class. One construct the base ran with a wrong
result now stops: an object literal at a built-in class's type (`const
fake: TextEncoder = { encode: … }`) fails the class's cast where
JavaScript calls the object's member (row `nominal-classes`, O-30). Two
checker results change with the declarations: a spread of a `Map` or a
`Set` (`{ ...m }`) has none of the class's accessors or methods, as
TypeScript's spread of a class instance drops them (`o.size` is TS2339;
the base accepted it and read `undefined` where its type said `number`,
JavaScript's value), and the types `MapConstructor` and
`SetConstructor`, gone with the values `Map` and `Set`, are TS2304 as
any name nothing declares (row `absent-globals`).

## 23. Drift, 4df3e80e to 19268bf9 (surveyed 2026-12-07)

`4df3e80e` is an ancestor of `19268bf9` (2026-12-07, "SUB-2645: Support
overloaded package functions as values", upstream main at INT-128's
start), seven commits; five change the contract crate: c5854c4c
(SUB-2641, #508, CD-036), e6a55df1 (SUB-2642, #509, CD-037), bd16fd5d
(SUB-2643, #510, CD-038), 5c08ab13 (SUB-2644, #512, CD-039) and 19268bf9
(SUB-2645, #513, CD-035); the others are a curated package
(`@submilli/fathom`, #506) and a server retry (SUB-2654, #511). Method
as in §17: `git diff 4df3e80e 19268bf9 -- crates/submilli-front-end` and
the engine's commits read for what they change of the contract's
meaning.

**23.1 The contract crate.**

- `GenericParameters::defaults: Box<BTreeMap<String, Type>>` (SUB-2641,
  serde default, omitted when empty): each type parameter's default in
  the declaration's own type parameters, a later one's naming an earlier
  one by `Type::TypeVar`; a generic function type's normal form renames
  them with its bounds, so two function types that differ in a default
  are two types. This compiler writes every default where it writes the
  list (D-751), in the tree and a package's declaration, and renders a
  caller's `<T = D>` (CD-036 `Implemented`).
- `TypePredicate::subject: PredicateSubject { Parameter, This }`
  (SUB-2642): a predicate of the receiver, `parameter_index` written `0`
  and ignored. This compiler writes `This` for every predicate of `this`
  (D-751, revising D-357's `Absent`), checks its subject in the
  validator, and renders a caller's `this is T` (CD-037 `Implemented`).
- `TypeKind::Class::static_accessors: Vec<StaticAccessorSig { accessor,
  function, visibility, doc }>` (SUB-2643, serde default): one entry per
  half, each naming its self-less function (conventionally
  `<class>#static#<name>#<get>` and `#<set>`), part of
  `has_private_names`, the type limits and the shapes; upstream's
  `static_export_entries` exports each public or protected half's
  function after the statics' methods and fields, and `runtime_types`
  keeps them (it clears `statics` and `static_fields` alone). This
  compiler writes each half of a class's static accessors (D-425's
  functions), exports them so, renders a caller's `static get`/`static
  set`, and lowers a consumer's read and write as the halves' calls
  (CD-038 `Implemented`).
- `TypeSymbol::type_only: bool` (SUB-2644, serde default): a class or
  enum exported as a type alone, whose value a consumer may not use;
  upstream's renderer writes `export type { C }`. This compiler sets it
  for a class or enum a package exports so, and renders a caller's so
  (CD-039 `Implemented`).
- `RuntimeFunction::has_rest` and `generic_count` (SUB-2645): what an
  overloaded package function's implementation takes, for its value
  (`FunctionRef` of an overloaded function, typed as the intersection of
  its signatures; `InstantiateFunction` of a generic overload's). This
  compiler writes no `runtime_functions` (its tests fill the fields);
  the value of an overloaded package function is written as CD-035 has
  it (`Implemented`, INT-125, D-1398): the `FunctionRef` typed as the
  intersection, each call a view of it as the resolved signature at the
  call's argument count, or `Object`'s call signature where the call has
  a spread.

**23.2 The engine.** Codegen imports a dependency class's public and
protected static accessor halves as functions
(`codegen/imported_classes.rs`), counts them as the class's statics in
a dependency's usage (`codegen/dependency_usage.rs`), and binds an
overloaded function's value to its one implementation through a cached
adapter (SUB-2645). The runtime's own
declarations regenerate byte-identical at the pin (no built-in declares a
default, a `this` predicate, a static accessor or a type-only export).

**23.3 The parity ledger.** The re-pin changes no ledger entry's result:
every listed script fails as before and every other runs as stated
(the parity run at the pin, before the builds). INT-128 adds one entry,
I-621's `packages/modules/synthesized_alias_export` (SUB-2640, stage
`codegen`), and four package cases that run as stated
(`type_parameter_defaults`, `this_predicates`, `static_accessors`,
`type_only_classes`). The comparison with upstream's front end reads
ours without `type_only` and an export entry repeated with the same
name, target and kind once, as upstream's front end writes no
`type_only` and gives a type's entry at each name it is exported under
(D-751).

## 24. Drift, 19268bf9 to e319ffe7 (surveyed 2026-12-23)

`19268bf9` is an ancestor of `e319ffe7` (2026-12-23, "Release v0.6.6"),
nineteen commits. The contract crate is released on its own since
SUB-2779 (#531): `submilli-front-end` 0.7.0 is made from `7420ff50`, and
`submilli-engine` 0.6.6 from `e319ffe7`; the two commits between them change
neither crate's sources. This repository depends on the releases (D-994).
Method as in §17.

**24.1 The contract crate.** No type's shape changes.

- `mangle` (SUB-2639, #516): each segment of a mangled name is
  percent-encoded (`%` is `%25`, `#` is `%23`), so `#` joins segments alone.
  `extend_name`, `package_of`, `last_segment` and `unescape_segment` are new.
  A private name's static is `<class>#static#%23n`, a type of a block
  `<package>#Box%2512%251`, the prelude's internal functions
  `submilli:prelude#ObjectConstructor#%23getField`. A name made of several
  segments is built by `extend`, one at a time: a static accessor's half is
  `extend(static_member(C, "p"), "<get>")`, whose text is unchanged. This
  compiler builds the names it makes beside a class's statics so
  (`lowering/static_names.rs`, D-996), and shows a name's segments
  unescaped. A module path and an export name that hold `#` lower since
  INT-137 (D-998), each one segment of its names.
- A declaration may hold another package's class, function or variable
  under that package's mangled name, with no `ExportEntry` (SUB-2675, #517;
  CD-041's form, which this compiler writes since INT-136).
- `TypedAst::spread_mask_fields` is kept for front ends and read by no
  codegen (SUB-2695, #528): a spread copies every own property of the value,
  as JavaScript does. This compiler still writes it.
- `runtime_type_is_testable` admits a bigint literal (SUB-2464);
  `rename_capturing_binders` counts a `GenericParam`'s name (SUB-2400).

**24.2 The engine.**

- The runtime's fixes, each with its row of `docs/divergences.md` §12:
  SUB-2343, SUB-2430, SUB-2431 (and with it SUB-2451), SUB-2464, SUB-2465
  (and with it SUB-2688), SUB-2466, SUB-2483, SUB-2490, SUB-2634, SUB-2676;
  SUB-2653 is a row of §11.
- A `Cast` of no check of a type parameter's erased value is tested against
  its type argument (SUB-2465's fix): row `erased-view-check`, I-868.
- The engine's rules reject a named property written onto an array, by an
  assignment or by `Object.assign` (SUB-2357, SUB-2391, #522): row
  `built-in-expando-property`.
- A global `<class>#static#<field>` that the class's `static_fields` does not
  list is a static slot of the subclass that reads its parent's until it is
  written (SUB-2695). No global this compiler writes is one: the ones it
  makes have a mark's segment after the field's.
- A declared field with no initializer is an own property holding
  `undefined`, a field's narrowing guard tests the declared type, and an
  object rest of an indexed source leaves its names out (SUB-2695), as this
  compiler's trees already ran.
- Each function's prologue checks the call stack, and past the limit a
  `RangeError` is thrown (SUB-2430).

**24.3 The runtime's declarations.** The prelude's thirteen internal
functions of `ObjectConstructor` have the escaped names; `Map` and `Set` give
each type parameter the default `unknown` (SUB-2653); `NoAnswerError`'s
reason may be `"dismissed"`, and `submilli:human`'s `AskOptions` has
`dismissWhen?: DismissCondition` with the types `DismissCondition` and
`DismissParamValue` (SUB-2700). Nothing else differs.

**24.4 The parity ledger.** Eight entries leave it: scripts 241, 553, 852,
853, 961, 962 and 982 and the package case `static_setter_writes_its_field`.
Four fail earlier (236, 253, 334 and 366, rejected by the engine's rules).
Three join it (374, 459 and 496, I-868). Eight scripts are added for fixes
whose rows had none (`1057` to `1064`), SUB-2451's among them, and run with
no entry. Of upstream's package fixtures five are its new texts and three are
new.

## 25. Drift, e319ffe7 to f354577a (surveyed 2026-12-25)

`e319ffe7` is an ancestor of `f354577a` (2026-12-25, "Release v0.6.7"),
sixteen commits. `submilli-front-end` 0.8.0 is made from `784e18f8` and
`submilli-engine` 0.6.7 from `f354577a`; the two commits between them change
neither crate's sources. Method as in §17.

**25.1 The contract crate.** Each new field has a default, so a declaration
written before it reads as before.

- `TypeKind::Class.abstract_class` and `TypeKind::is_abstract_class` (CD-043,
  SUB-2683): the class is declared `abstract`, whatever its members. Codegen
  reads neither. Written since INT-139, and the renderer of a consumer's scope
  writes such a class `abstract`.
- `inherited_from` on `MethodSig`, `FieldSig` and `StaticAccessorSig` (CD-046,
  SUB-2684): the class that declares a static its subclass lists. Written since
  INT-138, and since INT-182 on every listed static, whether or not the package
  exports the class that declares it (D-1318); the renderer then leaves the
  static to that class, which a consumer's scope completes from the marks where
  the declaration drops its statics (`global_scope/completed_statics.rs`).
- `reads_this` on `MethodSig` and `StaticAccessorSig` (CD-042, SUB-2682): the
  static reads `this` (or `super`). Written and read since INT-138 (D-1077).
  An absent field reads as `false`, which holds of a package that upstream's
  front end compiled (it rejects `this` in a static member).
- `TypedExprKind::PrivateStaticDefined { mangled }` (SUB-2659, #547): whether a
  private static field's initializer has run. A brand check of one is `o === C
  && d`; this compiler writes it so, and the check of a known class as `d`
  alone (`lowering/private_names.rs`, D-1020).
- `TypedAst::widened_missing_reads` may list the `Undefined` that initializes a
  binding of `maybe_missing_locals` (CD-047, SUB-2690). Written since INT-143 for
  the missing value of a `?.` that tests a read (D-1258).
- `CompiledPackage::test_surface`'s documentation: a value a module re-exports from
  another package keeps that package's name, and a test imports it from there
  (SUB-2673). Written so since INT-136.
- `PackageDeclaration::check_type_limits` measures an index signature's key
  (SUB-2678): `well_formed::check_measured` is deleted (I-651).
- `FileId::CSV`; `FileId::FIRST_RESERVED` is `u32::MAX - 30`.

**25.2 The engine.**

- The runtime's fixes, each with its row of `docs/divergences.md` §12:
  SUB-1834, SUB-2427, SUB-2428, SUB-2435, SUB-2458, SUB-2659, SUB-2702 and
  SUB-2817. SUB-2241 and SUB-2652 are answered as documented differences: their
  rows stay.
- An overloaded method of a host interface is called as any method, with the
  parameters, type arguments and result of the signature the call resolved to;
  codegen adapts the boxing to the one host function (SUB-2694).
- `filter`, `find` and `findLast` test the elements a guard passed against the
  predicate's type at run time (SUB-2694).
- `new Array(n).fill(v)` runs by `ArrayConstructor#withLength` (SUB-2806), and
  `new Array(a, b)` by `ArrayConstructor#<new>` (SUB-2628): INT-154 lowers the
  first (`lower_filled_length` of `lowering/calls.rs`), and the second is the
  construct signature's call.
- The check-discipline rule keeps a new value the body's own after `fill` or
  `sort` (SUB-2815).
- `fs.lines()` is buffered, and host calls no longer contend for one lock
  (SUB-2796).

**25.3 The runtime's declarations.** The prelude and one new package differ;
the other sixteen files are byte for byte the same.

- `Array#every`, `filter`, `find` and `findLast`: the predicate overload `<S
  extends T>(guard)` first, then the plain one. The read-only view this
  compiler renders of them passes its callbacks a `readonly T[]`, as
  TypeScript's `ReadonlyArray` does.
- `Array#flat`'s depth has the default `1`; the internal file's `flat` stays
  (row `flat-static-type`).
- `ArrayConstructor`: `new <T>(arrayLength: number): T[]` and `new <T>(...items:
  T[]): T[]`, no `any[]` signature and no call signature (I-908); `from` with
  no mapper, with one, and with one that may be `undefined`; `isArray(value:
  unknown): value is unknown[]` in place of `value is T & unknown[]`.
- `Object.assign`: TypeScript's four signatures, the last giving `unknown`.
- `Set#intersection` gives `Set<T & U>`.
- `Date`, a value of `DateConstructor` that holds `UTC` alone (SUB-2807), its
  six optional fields `OmittedNumber`s (an `undefined` is `NaN`): in the global
  scope since INT-155, a call a `MethodCall` of `UTC` on the `GlobalRef` of
  `Date`, and any other use of the name STC0027 (D-1108).
- The documentation of `Object.keys`, `values` and `entries` and of
  `RegExp#source`.
- `submilli:csv` (SUB-2804): `parseRows`, `parseRecords`, `readRows`,
  `readRecords`, `stringify` and their three types.

**25.4 The parity ledger.** Five entries leave it: scripts 246, 940, 943, 1003
and 1077. No entry joins it or changes its failure. Six scripts are added
(`1081` to `1086`). Of the curated packages, `github`'s source is new (#533),
so two of its lines name other places. Of upstream's suites
(`conformance/upstream`), five fixtures are new, and 26 more cases pass than at
`e319ffe7`; no line has the reason `?`.

## 26. Drift, f354577a to 8f37a4b9 (surveyed 2026-12-30)

`f354577a` is an ancestor of `8f37a4b9` (2026-12-30, "Release v0.6.8"),
seventeen commits. `submilli-front-end` 0.9.0 is made from `4db80b63` and
`submilli-engine` 0.6.8 from `8f37a4b9`; the contract crate is the same at both.
Method as in §17.

**26.1 The contract crate.** One field, with a default, so a declaration written
before it reads as before.

- `ValueSymbol::type_only` (CD-103, SUB-2883): every export of the name is a
  type-only one (`export type { f }`), so a consumer may write `typeof f` and
  use no value. `PackageDeclaration::exported_value(name)`, hidden from the
  documentation, is the value of a name that is not one. This compiler
  writes it since INT-214 (D-1790).

**26.2 The engine.**

- The runtime's fixes, each with its row of `docs/divergences.md` §12: SUB-2374,
  SUB-2376, SUB-2455, SUB-2489, SUB-2640, SUB-2270 (with SUB-2848), SUB-2636 and
  SUB-2858; in part SUB-2390 (row `array-base`), SUB-2465 (row
  `erased-view-check`) and SUB-2828 (row `stale-library-values`).
- Fixes of defects this compiler's tests had not met: arithmetic on an open type
  parameter and operations on a value typed by a bare alias (SUB-2670, SUB-2827,
  SUB-2626, SUB-2837), and the parse of host functions of the same parameters
  (SUB-2605).
- A spread's copy of a class's instance has no getter of the class: a read of one
  off the copy throws `MissingValueError`, where it gave `undefined` or an earlier
  value (SUB-2131).
- `TextDecoder.decode` replaces invalid UTF-8 by U+FFFD, as JavaScript does.
- The authority analysis reads an alias's body, and gives an element read and an
  interface read the effect of a possible accessor (SUB-2679); a function or a
  variable exported as a type alone is private to it (SUB-2883).
- The check-discipline rule follows an element that a `for…of` takes (SUB-2814).
- The rule of a derived constructor counts a `super(…)` in a `for` loop's head
  (SUB-2489), and one that runs again throws a `ReferenceError`.
- Upstream's front end reports compile errors in TypeScript's words, its own facts
  and repairs in the help (SUB-2691), a duplicate import as TypeScript does
  (SUB-2888). The engine's rules this compiler runs keep their words but those
  TypeScript has too, which the profile's TypeScript options report first.
- `scripts/diagnostics-parity.py` reads a message of a string literal and one
  of `typescript_messages.rs` (D-1750); an
  `expect-help` line of upstream's fixtures belongs to the error above it
  (SUB-2889), and is compared no more than before (D-1524, DIA-008).

**26.3 The runtime's declarations.** The prelude and eight packages differ; the
others are byte for byte the same.

- `ArrayConstructor` declares the call signatures `<T>(arrayLength: number): T[]`
  and `<T>(...items: T[]): T[]` beside its construct ones (SUB-2823), run by
  `ArrayConstructor#<call>`.
- `assert` is `asserts condition` (CD-147, SUB-2884: `AssertsTruthy` of its first
  parameter). The internal file's own `assert` stands in its place and
  asserts too, so a read past it is narrowed (PRF-134, D-1802).
- The arrays a host function only reads are `readonly` (SUB-2773): the parameters
  and fields of `submilli:code`, `csv`, `embedding`, `git`, `http`, `human`, `llm`
  and `ws`, and `Uint8Array`'s `new` and `fromArray`. A field stays writable
  (`RecordOptions.columns?: readonly string[]`), so a caller's own interface with a
  writable `columns?: string[]` is TS2345 there (row `writable-member-invariance`).
- `ObjectConstructor##getRequiredField`, a value codegen calls (SUB-2131).
- The documentation of `MissingValueError`, `TypeError` and `TextDecoder`.

**26.4 The parity ledger.** Ten entries leave it: scripts 141, 320, 496, 1103,
1105, 1150, 1151, 1194 and 1202, and the package case `synthesized_alias_export`;
361 keeps its entry with another failure. Six scripts are added (`1446` to
`1451`), the last with an entry (SUB-2877). The curated packages' authority lines of I-664 and I-665 are gone. Of
upstream's suites (`conformance/upstream`), whose fixtures changed in some 1,080
files, no line has the reason `?`; `counts.tsv` holds the counts.

## 27. Drift, 8f37a4b9 to d77f62a4 (surveyed 2027-01-01)

`8f37a4b9` is an ancestor of `d77f62a4` (2027-01-01, "Release v0.6.9"), five
commits. `submilli-engine` 0.6.9 is made from it; `submilli-front-end` stays
0.9.0. Method as in §17.

**27.1 The contract crate.** No file of it changed.

**27.2 The engine.**

- A call by name of an overload passes what the implementation takes (SUB-2882,
  row `overload-direct-call`).
- A method called on a type parameter's value that a test narrowed to an array
  takes the array out of its slot (SUB-2910, row `narrowed-parameter-array-method`),
  and so does one on an interface whose base is an array (SUB-2390, row `array-base`).
- The variable of a `for…of` that is assigned and captured keeps its type with
  `null` (SUB-2908, row `captured-loop-variable-write`).
- An interface nested in its own type argument has a JSON Schema (SUB-2848).
- A run-time check that nests through too many interfaces is a compile error,
  where it overflowed the stack (SUB-2919).
- `Number(value)` converts any value as JavaScript does, by `valueOf` and then
  `toString`, and charges fuel for it (SUB-2904); a `bigint` too.
- `flatMap` takes what its callback gives as one element where it is no array
  (SUB-2923).
- Upstream's own front end types `Object.values` and `entries` by their argument and
  tests the values of fields at the call (SUB-2899): a `TypeError` where a value
  is not of its field's type. This compiler writes no such test (D-2032).
- `ARTIFACT_SCHEMA_VERSION` is 27: an artifact compiled before is compiled again.

**27.3 The runtime's declarations.** The prelude and `submilli:http` differ; the
others are byte for byte the same.

- `ObjectConstructor.values` and `entries`, from `(obj: unknown)` to TypeScript's two
  signatures: `values<T>(obj: { readonly [key: string]: T } | { readonly length:
  number; readonly [key: number]: T }): T[]` and `values(obj: {}): unknown[]`, and the
  same of `entries` with `[string, T][]` and `[string, unknown][]` (row `array-api`).
  A value typed `unknown`, which they took, is TypeScript's TS2769 now. The second
  signature gives `unknown` where TypeScript's gives `any`, so what it gives is such
  a value too.
- `NumberConstructor`'s call and its function take `unknown`, from a union of the
  primitives.
- `Array.flatMap`'s callback gives `readonly U[] | U`, from `U[]`.
- `submilli:http`: the body of `post`, `put`, `patch` and `request` is `string |
  Uint8Array | object | null`, from `string | readonly unknown[] | Uint8Array |
  Record<string, unknown> | null | undefined` (SUB-2902). A function there throws a
  `TypeError`.

**27.4 The ledgers.** Four entries leave the parity ledger: scripts 361 and 1475
(SUB-2390), and the package cases `overloaded_direct_call_of_fewer_arguments` and
`overloaded_generic_direct_call_of_fewer_arguments` (SUB-2882). Six scripts are added
(`1490` to `1495`), none with an entry. The 27 curated packages compile, and the one
cause left in their comparison is I-670. Of upstream's suites
(`conformance/upstream`) no line has the reason `?`.

## 28. Drift, d77f62a4 to 9552962d (surveyed 2027-01-01)

`d77f62a4` is an ancestor of `9552962d` (2027-01-01, "Release v0.6.10"), six
commits. `submilli-front-end` 0.9.1 is made from `0c493f42` and
`submilli-engine` 0.6.10 from `9552962d`; the contract crate is the same at
both. Method as in §17.

**28.1 The contract crate.** No type changed. The documentation of
`widened_missing_reads` says more of a composite value (SUB-2873): of a
conditional, `??`, `||` and `&&`, a part that is not listed is present, so an
`undefined` it gives is the value. This compiler lists every part that may be
a read that finds none (`lowering/missing_reads.rs`, `widen_parts`), as it did,
and since INT-617 the operator of a logical assignment too (to a local, or to a
module's variable or a field whose type names `undefined`), whose missing value
a local took as present before (D-2189).

**28.2 The engine.**

- A local's present flag is that of the part which gives its value, through a
  conditional's branches, the sides of `??`, `||` and `&&`, a sequence's and an
  effect's result, an assignment's value and a cast (SUB-2873, row
  `present-undefined-in-a-generic-local`).
- A function held at a type of a rest parameter takes the packed arguments one by
  one, and its own rest the others; a cast to such a type takes any function that
  requires no more than the parameters before the rest (SUB-1828, row
  `fixed-function-at-rest-type`), for which a tuple's elements do not count (I-4291).
- With it, a static method of a package's class that has a rest parameter takes the
  rest's first argument as the whole array where its value is read outside the
  package (SUB-2958, row `package-static-rest-value`): a defect new at this pin,
  in silence where the body runs on that value.
- `toString` of `Temporal` takes TypeScript's options (SUB-2952, SUB-2603).
- Upstream's own front end lets a class's `toString` and `toJson` declare parameters
  a caller may omit, and an override of them leave the inherited ones out; it
  compares such an override with each class above, not the direct base alone.
  TypeScript does not (row `retaken-override-parameter`).
- The server and the MCP client bound bodies, redirects and sessions (SUB-1350,
  SUB-2927 to SUB-2929): nothing of a front end's.

**28.3 The runtime's declarations.** The prelude differs; the others are byte
for byte the same.

- `toString(options?)` of `Temporal.Instant`, `PlainDate`, `PlainDateTime`,
  `PlainMonthDay`, `PlainTime`, `PlainYearMonth` and `ZonedDateTime`, which took no
  parameter, and the interfaces `Temporal.InstantToStringOptions`,
  `PlainDateToStringOptions`, `PlainDateTimeToStringOptions`,
  `PlainTimeToStringOptions` and `ZonedDateTimeToStringOptions`. Every member is
  optional and `readonly`.
- The internal `__value_defaults_fit` has no fourth parameter.

**28.4 The ledgers.** Four entries leave the parity ledger: scripts 386 and 424 and
the package case `overloaded_value_at_a_rest_type` (SUB-1828), and script 1242
(SUB-2873). Two come, of SUB-2958: the package cases
`statics_run_on_a_dependents_class` and `static_rest_value_takes_its_first_argument`,
which is new. Five scripts are added (`1505` to `1509`), one with an entry (`1508`, what
is left of SUB-1828, I-4291). The 27 curated packages compile. Upstream rewrote its tests so that both front ends accept
them (SUB-2949): of its suites (`conformance/upstream`), 177 more cases pass, 169
lines leave the ledger and 91 are new or changed; no line has the reason `?`.
