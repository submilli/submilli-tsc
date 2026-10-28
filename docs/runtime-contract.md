<!--
Adopted 2026-10-28 from a read-only survey of ~/git/submilli-public at e983a4f3.
This describes the contract this compiler mirrors and produces for the
runtime ("upstream", D-022). This repository keeps its own copy of these types
and entry points and stays as true to upstream as possible; every divergence
needs the operator's approval in docs/contract-divergences.md. Moving the pin
to a newer upstream commit is its own change: re-survey, update this file and
the contract crate's provenance, and propose a row for anything that cannot
follow upstream.
STALE PIN (found 2026-10-28 during the operator's review): the local
~/git/submilli-public checkout used for this survey was at e983a4f3
(2026-10-13), 86 commits behind upstream main (08c82029, 2026-10-24). Those
commits change the contract, among others: package build configuration
(PR #256: src/config.ts with `export declare const`, compile_package_configured,
package_config::{parameters, validate_inputs, resolve}); package test surfaces
(PackageSurface::WithTestModules, PackageTestSurface, tests importing non-entry
modules); typecheck_package_to_typed_ast; infer_with_transitive_for_owner_checked;
the `@tools` package (ScriptImports.tools). INT-001 re-surveys this document
at the commit it pins (fetch first; read with `git show <commit>:<path>`).
Correction applied on adoption: spread in call arguments is NOT supported by
the runtime (spec.md line 975, "Spread arguments at the call site are not
supported"); see docs/divergences.md row `call-spread`.
-->
# Submilli compiler/runtime contract (submilli-public @ e983a4f3)

Read-only survey, 2026-10-28. Repository: `~/git/submilli-public` (HEAD `e983a4f3`,
"Upgrade submilli-wasm to 0.1.12 (item N16) (#207)"). Paths below are under
`crates/interpreter/src/` unless they name another crate. Line numbers are at
HEAD. Signatures are abbreviated (`PD` = `PackageDeclaration`).

Headline facts:

- The "compiler" and the "runtime" are the same Rust crate, `submilli-engine`
  (`crates/interpreter`, Cargo.toml `name = "submilli-engine"`). The whole
  pipeline runs in the host process: source -> tokens -> AST -> TypedAst ->
  capture -> desugar -> codegen -> **WebAssembly module bytes** (Wasm GC +
  function references + exceptions). No TypedAst is ever serialized; `TypedAst`
  has no serde derives (`typed_ast.rs:862`).
- What crosses into execution is a Wasm binary (`Vec<u8>`) plus a
  `TypeInfoTable` (serde), and, for packages, a serde-JSON `PackageDeclaration`.
  The host compiles the bytes with `submilli-wasm` (a wasmtime fork, aliased as
  `wasmtime`, `Cargo.toml` workspace deps, version 0.1.12) and runs them.
- A replacement front end therefore has two possible seams: (a) produce the
  in-memory `TypedAst` (+ `Vec<Diagnostic>`, + `PackageDeclaration` for packages)
  that `capture`/`desugar`/`codegen` consume, or (b) produce Wasm directly. Seam
  (a) is what `submilli-tsc2` targeted (INT-002) and is the only realistic one.
- Compiler-side drift between the old checkout `60f2a857` and HEAD is nil: the
  three intervening commits touch runtime string building, conformance triage
  files, the engine version and plan documents only (details in section 8).

---

## 1. Compiler API

### 1.1 Pipeline (`compile.rs`)

Script (`compile_parsed_script`, `compile.rs:430-502`):

1. `parse_script` (`compile.rs:102`): `Asi::new(source, file)` lexer with
   automatic semicolon insertion -> `Vec<Token>` -> `parser::parse_checked`
   -> `lower_patterns` (destructuring lowering; "must run before
   type-checking", `compile.rs:138`).
2. `front_end_with_transitive` (`compile.rs:182-227`): merges
   `cached_runtime_package_declarations()` (prelude + host), the stdlib
   declarations, caller packages/MCP packages; calls
   `typechecker::infer::infer_with_transitive_checked(source, "main", &ast,
   &infer_refs, transitive)`, then `rules::check_script(&ta, &infer_refs)`.
3. If any `Severity::Error` -> `Err(diags.into())` (`compile.rs:446`).
4. `capture(ta)` (`typechecker/capture.rs:18`), `desugar(ta, file)`
   (`typechecker/desugar/mod.rs:212`).
5. `codegen::codegen_with_type_info` / `codegen_owned_by` against prelude +
   host + internal + stdlib + external + transitive declarations
   (`compile.rs:463-493`).
6. Returns `CompiledScript { wasm, type_info, warnings, timings }`.

Package (`compile_package_sources`, `compile.rs:567-709`):

1. `infer::check_declaration_types(deps ∪ transitive)` (limits preflight).
2. Each module: `Sources::add(path, text)` -> lex/parse/lower
   (`parse_package_module`, `compile.rs:711`).
3. `infer::infer_package_checked(name, root_module, modules, sources,
   external_packages, transitive_packages)` -> `(TypedAst, PD, diags)`. The
   package rule pass (`rules::check_package`) runs **inside** this function
   (`typechecker/infer/mod.rs:673`), not in `compile.rs`.
4. `compile_capabilities::derive_package_requirements(&decl, &ta, stdlib,
   deps, transitive)` -> `(Vec<DerivedCapability>, warnings)`
   (`compile.rs:643`).
5. `authority::analyse(&decl, &ta, sources, all decls)` -> `AuthorityMap`
   (`compile.rs:653`).
6. `capture`, `desugar(ta, root_file)`, `codegen_package_with_type_info`.
7. Codegen fills `decl.runtime_functions`, `runtime_globals`,
   `closure_caches` (`compile.rs:698-700`).
8. Returns `CompiledPackage { wasm, type_info, declaration,
   required_capabilities, authority_map, warnings }` (`compile.rs:236`).

Every entry runs on a thread with at least
`compiler_limits::COMPILER_STACK_BYTES` of stack (`compile.rs:3-4`).

### 1.2 Public entry points

`compile.rs` (re-exported from `lib.rs`):

| Fn (line) | Signature (abbrev.) |
|---|---|
| `parse_script` (102) | `(source:&str, file:FileId) -> ParsedScript`; methods `external_imports() -> Result<ScriptImports{stdlib, registry_packages, mcp_servers: BTreeSet<String>}, CompileError>` (54), `has_errors()` (93), `diagnostics()` (97) |
| `typecheck_checked` (256) | `(source, file) -> Result<Vec<Diagnostic> /*warnings*/, CompileError>` (runs capture+desugar too, to enforce limits on the lowered tree) |
| `typecheck_parsed_checked` (270) | `(source, &ParsedScript, stdlib_defs:&[PD]) -> Result<Vec<Diagnostic>, CompileError>` |
| `typecheck_to_typed_ast` (306) | `(source, file) -> (TypedAst, Vec<Diagnostic>)` (conformance only; AST meaningful only if error-free) |
| `compile_script_checked` (329) | `(source, filename, file, packages:&[&PD], mcps:&[&PD]) -> Result<CompiledScript, CompileError>` |
| `compile_script_owned_by_checked` (345) | `(owning_package, source, filename, file, packages, mcps)`; package test files: entry stays `main`, Wasm name section names the package |
| `compile_parsed_script_timed_checked` (367) | `(source, filename, &ParsedScript, stdlib_defs:&[PD], packages, mcps)` |
| `compile_parsed_script_with_transitive_checked` (388) | `(... , transitive:&[&PD])` |
| `compile_package_checked` (504) | `(package_name, root_module:ModulePath, modules:&[PackageSourceModule{path, source}], dependencies:&[&PD]) -> Result<CompiledPackage, CompileError>` |
| `compile_package_with_transitive_checked` (524) | `(... , transitive:&[&PD])` |
| `compile_package_with_transitive_checked_for` (543) | `(stdlib: Stdlib, ...)` (optional `submilli:agents`/`skills`) |
| compatibility adapters (753-844) | `typecheck`, `compile_script`, `compile_script_owned_by`, `compile_parsed_script_timed`, `compile_parsed_script_with_transitive`, `compile_package`, `compile_package_with_transitive`: same inputs, `Err(Vec<Diagnostic>)` via `CompileError::into_diagnostics` |

Phase APIs (public):

- `typechecker::infer::infer(source, package_name, &Ast, packages:&[&PD]) ->
  (TypedAst, Vec<Diagnostic>)` (`infer/mod.rs:64`); `infer_with_transitive`
  (73); `infer_with_transitive_checked(...) -> Result<(TypedAst,
  Vec<Diagnostic>), CompileError>` (89).
- `infer_package` (281) / `infer_package_checked(name, root:ModulePath,
  modules: Vec<(ModulePath, FileId, &Ast)>, &Sources, external:
  BTreeMap<String, PD>, transitive: BTreeMap<String, PD>) -> Result<(TypedAst,
  PD, Vec<Diagnostic>), CompileError>` (306).
- `typechecker::rules::check(&TypedAst)` (`rules/mod.rs:30`),
  `check_script(&TypedAst, deps:&[&PD]) -> Result<Vec<Diagnostic>,
  CompileError>` (36), `capability_binding_type(pkg, deps, ty, path) ->
  Option<Type>` (52, used by `submilli-build/src/capabilities.rs`).
  `check_package` (87) is `pub(in crate::typechecker)`: not callable from
  outside the crate.
- `capture(TypedAst) -> Result<TypedAst, CompilerFailure>`
  (`capture.rs:18`); `desugar(TypedAst, FileId) -> Result<TypedAst,
  CompilerFailure>` (`desugar/mod.rs:212`).
- `codegen::codegen(source, filename, file, &TypedAst, deps:&[&PD]) ->
  Result<Vec<u8>, CompilerFailure>` (`codegen/mod.rs:696`); `codegen_owned_by`
  (713); `codegen_with_type_info` (741); `codegen_package_with_type_info(&Sources,
  file, &TypedAst, deps)` (759); all but the first return `GeneratedModule {
  wasm, type_info: TypeInfoTable, runtime_functions, runtime_globals,
  closure_caches }` (733).
- `compile_capabilities::derive_package_requirements` and `authority::analyse`
  are `pub(crate)`.
- Declaration providers: `runtime::stdlib_package_declarations()`
  (`runtime/host.rs:1785` -> `stdlib/mod.rs:263`, core list at 271-286:
  code, crypto, embedding, fs, git, http, llm, secrets, security, session, url,
  uuid, alphabetical, "codegen import-emission relies on this order");
  `runtime::prelude::cached_runtime_package_declarations() -> (&[PD] prelude,
  &[PD] host, &[PD] internal)` (`runtime/prelude/declaration.rs:206`): prelude
  = one merged `submilli:prelude`; host = `submilli:number`,
  `submilli:temporal` (`runtime/host.rs:1770`); internal = `submilli:json`,
  `submilli:mcp` (`runtime/host.rs:1778`); `Stdlib::core()` /
  `OptionalPackage::{Agents, Skills}` (`stdlib/mod.rs:49`); `submilli:test`
  (`stdlib/test.rs`).

Execution APIs (`runtime/`): `RuntimeConfig::engine()/wasmtime_config()`
(`runtime/mod.rs:464,475`), `store_async`, `install_runtime_store_bound`,
`install_package_modules_async(linker, store, &[LinkedPackageModule{module,
declaration, type_info}])` (`runtime/mod.rs:328`),
`instantiate_program_async(linker, store, &Module)` (`runtime/exec.rs:17`),
`dispatch_main_async(store, &Instance) -> Result<Option<String>>`
(`exec.rs:26`; calls export `main`, then `__main_output` to stringify),
`StoreData::install_type_info(TypeInfoTable)` (`runtime/mod.rs:319`),
one-shot `RuntimeConfig::run / run_compiled`.

### 1.3 Outputs and errors

- `CompiledScript { wasm: Vec<u8>, type_info: TypeInfoTable, warnings:
  Vec<Diagnostic>, timings: PhaseTimings{lex, parse, typecheck, capture,
  desugar, codegen} }` (`compile.rs:246`).
- `CompiledPackage { wasm, type_info, declaration: PD, required_capabilities:
  Vec<DerivedCapability>, authority_map: AuthorityMap, warnings }`
  (`compile.rs:236`).
- `CompileError { diagnostics: Vec<Diagnostic>, fatal: Option<CompilerFailure>
  }`; `CompilerFailure::{Limit{stage, span:Option<Span>, message, help},
  Internal{stage, span, message}}`; `CompilerStage::{Parse, Infer, Codegen}`
  (`compiler_error.rs`). `into_diagnostics` appends the fatal as an error
  diagnostic at `span` or `Span::at(FileId::COMPILER)`; Internal gets help
  "report this compiler error with the source program". Entry points cut a
  Limit span to its first line (`with_limit_span_cut`).
- Warnings are returned only on success (`warnings_only`, `compile.rs:745`);
  any `Severity::Error` aborts before capture/codegen.

### 1.4 Who calls what (production paths)

| Caller | Call |
|---|---|
| CLI `submilli check` | `crates/submilli/src/commands/check.rs:24` `typecheck(&source, file)`; renders with `diagnostics::render_collection` (:37) |
| CLI `submilli run` | `crates/submilli/src/commands/run.rs:449` `parse_script`; :450 `stdlib_package_declarations()` (drops `submilli:git` unless blueprint enables git); :452 `compile::compile_parsed_script_with_transitive`; :475/723-738 `Module::new` per package artifact wasm; :570 `Module::new(compiled.wasm)`; :590-591 `instantiate_program_async` + `dispatch_main_async` |
| CLI `submilli build` (package tests) | `crates/submilli/src/commands/build.rs:1039` `compile_script_owned_by` for `tests/*.test.ts`; :863/:870/:1070 `Module::new`; :1089-1090 instantiate/dispatch |
| Package build driver | `crates/submilli-build/src/driver.rs:100` `compile_package_with_transitive(name, ModulePath::from("lib"), modules, deps, transitive)` (decl caches at :66-68); writes artifacts |
| Doc-example check | `crates/submilli-build/src/doc_examples.rs:66` `compile_script` |
| Capability schema | `crates/submilli-build/src/capabilities.rs` uses `capability_binding_type`, `DocComment`, `PD` |
| Server execute | `crates/submilli-server/src/runner.rs:74` `parse_script`; :56 `external_imports()`; :296-305 `compile_parsed_script_timed` inside `compiler_thread::run` (`compiler_thread.rs:26`, thread of `COMPILER_STACK_BYTES`, panics caught as `CompilerThreadError::Panicked`); :363 `Module::new(engine, &compiled.wasm)`; :403 `instantiate_program_async`; :412 `dispatch_main_async`; `data.install_type_info` before store creation |
| Server package prep | `crates/submilli-server/src/app.rs:1038` `Module::new` per artifact; `PreparedBlueprintPackages{stdlib_declarations, script_declarations, modules}` (:1057); `selected_stdlib_declarations` (:1345) |
| MCP virtual packages | `crates/submilli-shared/src/mcp/catalog.rs` maps `tools/list` to a `PD` with `mcp_server = Some(server)` (:67); `discovery.rs:190` `defs_refs()` "as the slice `compile_script` wants" |
| Conformance | `crates/conformance/tests/support/case_errors.rs:127` `typecheck_to_typed_ast` |
| `submilli-blueprint` | does not depend on the engine |

Discovery/LLM tools (CLI and server) also use `packages::{docs, search,
builtins, builtin_lookup, render_declarations, suggest_filtered,
unknown_member_message, package_correcting_message, builtin_no_import_note,
catalog_filtered}` (`packages.rs:43-935`).

### 1.5 Host versus Wasm, and the artifact

- Compilation (lex through codegen) is native Rust in the host process: server
  worker on a dedicated compiler thread; CLI on its own thread.
- Codegen emits a Wasm module with `wasm-encoder` 0.248 (`codegen/mod.rs:43`).
  The module exports `main` and `__main_output` (`codegen/mod.rs:1802-1805`),
  imports functions and globals from modules named by each
  `PackageDeclaration::package_name` (`submilli:prelude`, `submilli:fs`,
  `@org/pkg`, ...) plus internal host modules (`__submilli_internal`,
  `runtime/host.rs:25`). It carries DWARF custom sections for backtraces
  (`codegen/mod.rs:2044-2058`), a `name` section naming the owning package,
  "the sole source of caller identity for capability checks"
  (`codegen/mod.rs:2060-2067`), and passive data segments for UTF-16 string
  and bigint pools.
- The engine (`runtime/mod.rs:475-512`): Cranelift, `OptLevel::None`, fuel,
  epoch interruption, `wasm_gc`, `wasm_function_references`,
  `wasm_exceptions`, GC heap charged to the tenant limiter.
- Per-request scripts: `CompiledScript.wasm` goes to `Module::new` immediately
  (never cached); `type_info` goes to `StoreData::install_type_info`.
- Packages: artifact directory (`crates/submilli-build/src/artifact.rs:31-40`,
  `ARTIFACT_SCHEMA_VERSION = 11`): `pkg.wasm`, `package-declaration.json`
  (serde JSON of `PD`), `type-info.json` (`TypeInfoTable`),
  `capabilities.yaml`, `metadata.json`, `docs/readme.md`, `sources.json`.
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

Files: `typed_ast.rs` (1,736 lines), `types.rs` (2,039), `shape.rs` (239),
`typechecker/infer/narrowing.rs` (2,036), `ast.rs` (1,086; `ExprId(u32)`,
`StmtId(u32)`, `Ident{name, span}`, `BinOp`, `UnOp`, `PostfixOp`,
`BindingKind`), `arena.rs` (304).

### 2.1 Container (`typed_ast.rs:862-944`)

`TypedAst` (Default, Clone, Debug; **not** serde). Private arenas `exprs:
Vec<TypedExpr>`, `stmts: Vec<TypedStmt>`, accessed by `try_push_expr/stmt`,
`try_expr/stmt(_mut)` returning `ArenaError` (max `u32::MAX` nodes). Public
fields:

- Program: `package_name` (default `"main"`), `globals: Vec<TypedGlobal{name,
  mangled_name, ty, kind: Let|Const, doc, span}>`, `functions:
  Vec<TypedFunction{name, mangled_name, generics, params: Vec<TypedParam>,
  return_type, type_predicate, body: StmtId, doc, span}>`,
  `top_level_statements` (the `_start` body; global initializers as
  `AssignGlobal`), `types: Vec<TypedTypeDecl::{Interface, Class, NumberEnum,
  StringEnum, Alias}>`, `shapes: Vec<Shape>`, `exports: Vec<ExportEntry{
  public_name, target, kind: Function|Global|Type, span}>`,
  `imported_packages: BTreeSet<String>`, `class_declaration_points`,
  `rebindable_globals`.
- Side tables: `parameter_default_prologues`, `closure_this`,
  `closure_names`, `nested_function_names`, `placeholder_closures`,
  `authored_arguments` (keyed by call span `(file, start, end)`),
  `authored_parameter_types`, `parameter_inputs`,
  `parameter_initializations`, `runtime_source_types`,
  `runtime_chain_types`, `spread_mask_fields`, `spread_omitted_fields`,
  `exhaustive_switches`, `runtime_type_tests: BTreeMap<Type,
  FieldNarrowingTest>`, `runtime_class_fields`, `runtime_class_parameters`,
  `runtime_class_contexts`, `runtime_field_guards`.
- `TypedParam { name, optional, ty, boxed, rest, default:
  Option<DefaultValue> }`.
- `TypedClassDecl { name, fields: Vec<TypedClassField{..., narrowing_check}>,
  static_methods, static_fields, constructor, inherited_ctor_params, methods,
  accessors: Vec<Getter|Setter>, extends: Option<MangledName>, implements,
  mangled_name, doc }`; field guards `FieldNarrowingCheck { declaration, test:
  FieldNarrowingTest::{NonNull, Shape(Type), Interface(..), Substituted,
  Representation}, minimal_test_target, message }` (serde, also stored in
  `PD`); `InterfaceCarrier` enumerates host carriers (Number, ..., Temporal*,
  Fs*, HttpResponse, SessionEntry, ...).

### 2.2 Expressions: `TypedExprKind` (43 variants, `typed_ast.rs:15-268`)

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
  Object|Function}`, `InstanceOf{value, class: ClassRef}`.
- Dispatch kinds:
  - `Call{mangled, args, type_predicate}`: direct `call`. `new C(...)`
    lowers to `Call` of `<C>#constructor` (`infer/expr.rs:3191-3311`).
  - `CallClosure{callee, args}`: `call_ref` through a value.
  - `McpCall{server, tool, args}`: through host `submilli:mcp.call`.
  - `GenericCall{mangled, type_args, args: Vec<GenericArgument{expr,
    is_generic}>, return_cast, type_predicate}`.
  - `IntrinsicCall{kind: Intrinsic::{Assert, JsonStringify, JsonParse,
    BigIntFromString, ToString}, args}`.
  - `MethodCall{receiver, iface: MangledName, name, args, type_predicate}`:
    codegen composes `<iface>#<name>` (direct thunk, else vtable).
  - `GenericMethodCall{receiver, iface, name, args: Vec<GenericArgument>,
    return_cast, type_predicate}`.
  - `SuperCtorCall{parent, args}`, `SuperMethodCall{owner, name, args}`.
- Construction and access: `ObjectLiteral{members: Vec<TypedObjectMember::
  {Computed, Value, Spread{source, by_name}}> (source order), fields:
  Vec<TypedObjectFieldOrigin{name, source: Literal|Absent|Spread{..,
  fallback}, optional, ty}> (canonical layout)}`, `ArrayLiteral{elements:
  Value|Spread, element_ty}`, `TupleLiteral{elements, element_types}`,
  `FieldAccess{receiver, name}`, `InterfacePropertyAccess{receiver, iface,
  name}`, `IndexAccess`, `OptionalChain{base, parts:
  Vec<TypedChainPart::{Field, InterfaceProperty, Index, Call{..,
  union_signature}, MethodCall{iface, ..}, NonNull}>}` (each part has
  `optional` and `result_ty`).
- Functions: `Closure{runtime_generics, params, return_type, body:
  Expr|Block, captured: Vec<CapturedVar{name, ty, boxed}>}` (`captured` is
  empty until `capture`).
- Narrowing and casts: `Narrowed{path, source, binding, cast_info, inner}`
  (dependent side of `&&`/`||`/ternary), `Cast{value, target_ty, check:
  Option<Box<Type>>}` (`check` = structural runtime test; `None` = proven
  upcast).

### 2.3 Statements: `TypedStmtKind` (21 variants, `typed_ast.rs:629-762`)

`Let{name, ty, value, boxed, doc}` (function-local; top-level lets are
globals), `ReboxLocal`, `Const`, `If`, `While`, `For` (pre-desugar),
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

### 2.4 `Type` (`types.rs:285-424`, 30 variants; Clone, Ord, Hash, serde)

`Number`, `NumberLiteral(LiteralF64)`, `BigInt`, `BigIntLiteral(String)`,
`String`, `StringLiteral`, `Uint8Array`, `Boolean`, `BooleanLiteral`, `Null`,
`Undefined`, `Void`, `Unknown` (absorbs unions), `Function{params, optional:
usize, ret, predicate, has_rest}`, `Object{fields: BTreeMap<String,
ObjectField{ty, optional, readonly, method}>, index:
Option<IndexSignature{value, readonly}>}`, `Array`, `Tuple(TupleType{elements,
optional})`, `Readonly(Array|Tuple)`, `Error` (already reported), `Never`,
`TypeVar(String)` (signature form), `GenericParam{id, name}` (body form),
`Refined{original, ty}`, `InterfaceRef{mangled, package, name, args}`,
`ClassRef{..}`, `NumberEnum{.., member}`, `StringEnum{.., member}`,
`Union(Vec)` (canonical: sorted, deduplicated, flat, no `Error`, at least 2
members; build only via `Type::union`), `Alias{mangled, package, name, args,
ty}` (callers must `peel()`), `AliasRef{..}` (recursion back-edge only).
Identity: `Package` compares equal always, so the mangled name is the
identity. `LiteralF64` uses bit equality and canonicalizes `-0`. There are
no intersection, conditional, mapped, indexed-access, template-literal,
`keyof` or `symbol` types. Map, Set, RegExp, Error, Iterator and Temporal are
prelude `InterfaceRef`/`ClassRef`s.

`Shape::{Object{fields, index}, Array, Tuple, Union}` (`shape.rs:9`) is the
set of anonymous structural types that need Wasm GC subtypes. It is deduped
by `canonical_display`.

### 2.5 Narrowing and casts (`infer/narrowing.rs`)

`ReferencePath { root: BindingId::{Local{name, decl_scope}, Global(Mangled),
This}, chain: Vec<PathElem::{Field, Index(LiteralValue), Key(BindingId,
KeyKind)}> }`. `CastInfo { from_ty, to_ty, cast_kind: CastKind::{NonNull,
Unbox, RefSubtype} }` (`:261-282`); `cast_info_for(from, narrowed)` must stay
in sync with codegen's `emit_narrowing_cast` (`:284`). Narrowing is emitted
as explicit nodes: `NarrowRegion` around then/else blocks and switch-case
bodies, `Narrowed` around the dependent operand, `LocalNarrowRef` reads of a
synthetic `#narrow_<N>` binding, and `AssignLocal.narrowed_shadow_ty`.

### 2.6 What codegen relies on being pre-resolved

Codegen "never re-infers". The producer must supply all of the following.

- Calls: dispatch kind, callee mangled name, declaring interface identity
  (`iface`), `Dispatch` from the dependency declaration, `type_args`,
  per-argument `is_generic` boxing flags, and `return_cast`.
- Arguments: defaults are already spliced (`DefaultValue` materialized per
  call), the rest argument is packed into an array, and `args.len() ==
  params.len()`. The originals are kept in `authored_arguments`.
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
  scripts are package `main`).
- Template literals lowered to concatenation with `IntrinsicCall(ToString)`.
- `new` lowered to `Call` of `#constructor`.
- Destructuring already lowered (by `lower_patterns` on the AST).
- Pre-desugar forms (`For`, `ForOf`, `DoWhile`, statement-position postfix)
  are expected and handled by `desugar`.
- `capture` fills `boxed` and `captured`, so the producer leaves them
  `false` and empty.

### 2.7 Validation and invariants

There is no full TypedAst validator.

- Before inference, `infer_with_transitive_checked` (`infer/mod.rs:89-106`)
  validates the input AST: `ast.validate_source` (`source_validation.rs`,
  spans), `tree_height::check_syntax` (height at most 256),
  `validate_lowered_patterns` (`infer/mod.rs:1271`: no `LetPattern`,
  `ConstPattern`, `ForOfPattern` or pattern params remain), and
  `check_declaration_types` on every dependency.
- On the TypedAst, `tree_height::check_typed` (height at most 1,024) runs at
  infer end, in `check_script`/`check_package`, and at codegen entry
  (`codegen/mod.rs:790`).
- Arena reads are checked. A bad id is `CompilerFailure::Internal`, and so is
  a missing codegen registration (`codegen/invariant_tests.rs`,
  `tests/checked_typed_phases.rs`).
- Open item Q02 in `plans/sub-633-panic-inventory.md:684-694`: embedded `Type`
  trees in a public `TypedAst` are not bounded by the arena check. Whether the
  contract is "compiler-produced only" is undecided.
- The codegen runtime-testable allowlist is `runtime_type_is_testable`
  (`typed_ast.rs:1234-1282`).

---

## 3. PackageDeclaration (`package_declaration.rs`, 1,403 lines)

### 3.1 Structure (serde; `:20-53`)

```
PD { runtime_functions: BTreeMap<Mangled, RuntimeFunction{params, ret}>,
     runtime_globals: BTreeMap<Mangled, Type>,
     package_name: String,            // also the Wasm import-module name
     mcp_server: Option<String>,      // @mcp/<server> virtual package
     values: BTreeMap<String, ValueSymbol>, types: BTreeMap<String, TypeSymbol>,
     runtime_types: BTreeMap<String, TypeSymbol>,   // hidden, every module
     runtime_generics: BTreeSet<Mangled>, shapes: Vec<Shape>,
     namespaces: BTreeMap<String, NamespaceSymbol>, // prelude only (Math; Temporal in submilli:temporal)
     closure_caches: BTreeSet<Mangled> }
ValueSymbol { name, mangled_name, declaration_span, kind: ValueKind }
ValueKind::{ Function{generics, params: Vec<Param>, ret, type_predicate, doc},
             Let{ty, doc}, Const{ty, doc} }
Param { name, ty, default: Option<DefaultValue>, optional, rest }
DefaultValue::{Undefined, Number, OmittedNumber{omitted, undefined}, String,
               Boolean, Null, EmptyArray, EmptyObject, GlobalConst(Mangled),
               EnumVariant{enum_mangled, variant, value}}
TypeSymbol { name, mangled_name, declaration_span, kind: TypeKind }
TypeKind::{ Interface{generics, methods: BTreeMap<_, MethodSig>, properties:
              BTreeMap<_, PropertySig{ty, readonly, optional, intrinsic, doc}>,
              index, dispatch: Dispatch::{Direct, Static, VTable}, doc},
            NumberEnum{variants, doc}, StringEnum{variants, doc},
            Alias{generics, ty, doc},
            Class{generics, fields: BTreeMap<_, FieldSig{ty, visibility, readonly,
              optional, doc}>, narrowing_checks, methods, method_visibility,
              accessors: Vec<AccessorSig::{Getter, Setter}>, constructor: Vec<Param>,
              constructor_visibility, statics, static_visibility, static_fields,
              extends: Option<ClassExtends{parent, args}>, implements, doc} }
MethodSig { optional, generics, params, ret, predicate, doc }
NamespaceSymbol { name, mangled_prefix, declaration_span, values, types, namespaces, doc }
```

`DocComment { span, summary, params, returns, capabilities: Vec<DocCapability>,
throws, deprecated, examples, unknown_tags }` (`doc_comment.rs:14-24`) rides on
every symbol. `@capability` tags drive capability schemas and rules.

### 3.2 Production

- Scripts produce no declaration. `PD::from_typed_ast` exists (`:69`) for
  single-file use.
- Packages (`infer_package_checked`, `infer/mod.rs:306-693`): modules are
  inferred in `import_graph::topo_order`.
  - Every module's types go to `runtime_types`, with class statics stripped
    (`:600-616`).
  - Only the root module's exports become `values`/`types` (`:618-622`), and
    `TypedAst.exports` holds the root public exports.
  - `runtime_generics` collects generic functions and re-exports.
  - `refresh_shapes()` (`:661`).
  - Codegen later fills `runtime_functions`, `runtime_globals` and
    `closure_caches` (`compile.rs:698-700`).
- Hand-written producers: the prelude (`runtime/prelude/declaration.rs`,
  merged with Rust-side value symbols at `:231`), host and internal packages,
  stdlib modules (`stdlib/*/package_declaration()`), `submilli:test`, and the
  MCP catalog (`submilli-shared/src/mcp/catalog.rs`, built from JSON Schema).

### 3.3 Consumption

- Inference: `packages_by_name` (importable) and `type_only_packages`
  (transitive; `import` from them is an error) (`infer/mod.rs:107-111,
  227-235, 385-397`). `populate_prelude` puts prelude globals in scope, and
  `populate_imports` resolves bare specifiers (`infer/imports.rs:211+`).
- Codegen: every dependency declaration, to build Wasm imports and to
  reconstruct imported class layouts. Missing transitive declarations show up
  at link time as "imported global type mismatch" (`compile.rs:513-523`).
- Rules (`rules/declarations.rs` `TypeDeclarations::for_script/for_package`).
- Capability and authority analysis.
- Discovery rendering: `packages::render_declarations` produces `.d.subm`
  text one way. Nothing parses declaration text back in.

### 3.4 Serialization and limits

- Serde JSON in artifacts (`package-declaration.json`). f64 values use
  `artifact_f64` encoding. The `ARTIFACT_SCHEMA_VERSION` history is at
  `artifact.rs:13-31`.
- `check_type_limits()` (`:177`) runs `check_namespace_limits`
  (`MAX_NAMESPACE_DEPTH` 128, `MAX_NAMESPACE_NODES` 65,536,
  `MAX_NAMESPACE_PATH_BYTES` 1 MiB) and `type_size::check` on every contained
  type (nodes at most 65,536, depth at most 512).
- `infer::check_declaration_types` (`infer/mod.rs:1607-1636`) maps a failure
  to `CompilerFailure::Limit` ("package `X` declares a type beyond a compiler
  limit", help "rebuild the package with a compiler that enforces the same
  limits"), or to `Internal` on allocation failure. It runs at the start of
  `infer_with_transitive_checked`, `infer_package_checked` and
  `compile_package_sources`.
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
  `SKILLS = u32::MAX-23`, and `COMPILER = FIRST_RESERVED = u32::MAX-24` for
  spanless fatals (`span.rs:14-43`).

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
  (`submilli-server/src/error.rs:24-59`, built at `runner.rs:549-605`). The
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
  (`infer/diagnostics.rs:32-170, 305-445`).
- **Narrowing-invalidation hints** (plan 75.17a): a help plus a note pointing
  at the write or closure that killed the narrowing
  (`narrowing_invalidation_hint`, `:276-300`).
- **Member listings**: "valid fields: ..." for excess object-literal fields,
  and "exports: ..." for unknown package exports.
- **Package discovery**: "packages loaded for this compilation (not the full
  catalog): ..." plus "use your package-discovery tool ...";
  `available_modules_help_from_paths` for a missing root module.
- **Notes for the "why"**: "declared as `const` here"; "`Base` caught here";
  check-discipline chains.
- **Discovery tools outside compilation** (`packages.rs`):
  `unknown_member_message` ("name the head, then list what it actually has,
  so the repair is one edit", `:821`), `suggest_filtered`,
  `package_correcting_message`, `builtin_no_import_note`, and
  `builtins_pointer`.
- **Error budget**: the parser stops after `MAX_ERRORS = 20`
  (`parser.rs:10`) and the lexer after `MAX_LEXER_DIAGNOSTICS = 20`.

### 4.4 Verbatim examples (HEAD snapshots, `crates/interpreter/tests/snapshots/`)

1. `diagnostic_snapshots__b3_unresolved_identifier_suggests_close_local`:
   `error: unresolved identifier \`pi2\`` / `help: did you mean \`pi\`?`
2. `..._b3_unknown_type_suggests_close_builtin`: `error: unknown type
   \`numbre\`` / `help: did you mean \`number\`?`
3. `..._b1_field_not_found_on_object`: `error: field \`z\` does not exist on
   \`{ x: number; y: number }\`` / help lifts the type `{ x: number; y:
   number; }`. With a near miss (docs `language.md:218-236`): `error: field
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

Observed with the installed `submilli 0.3.0` binary (Oct 6, older than HEAD):

- `error: package \`submilli:fs\` does not export \`readFil\`` / `help:
  exports: \`DirEntry\`, ..., \`writer\``
- `error: package \`fs\` not found` / `help: packages loaded for this
  compilation (not the full catalog): ...` / `help: use your
  package-discovery tool to list available packages, or check the blueprint
  configuration`
- `error: \`any\` is not supported` / `help: annotate a concrete type instead
  — an object shape like \`{ id: string }\`, a named \`interface\`, or
  \`unknown\` (a safe dynamic type you narrow before use)`
- `error: the \`delete\` operator is not supported` / help (HEAD,
  `infer/expr.rs:1805-1822`): "keep runtime keys in a `Map` and remove one
  with `map.delete(key)`" or "declare the field optional (`x?: T`) and assign
  `undefined` to clear it"

### 4.5 What an LLM would still want

- Stable error codes, and their mapping to TS codes.
- `help` and end positions in the JSON payload.
- Machine-applicable fix-its (span plus replacement); every repair hint today
  is prose.
- Several ranked suggestions instead of one.
- Targeted messages for unsupported syntax. Today `async function`,
  `await`, `var`, labels, `for-in`, class expressions, object-literal
  getters, prefix `++`, `function*`, intersections, conditional and mapped
  types, overload signatures and `namespace` produce generic parse errors
  ("expected `;` after expression", "expected expression") that cascade into
  "`return` outside function" and "missing `main`" (seen with 0.3.0).
- Parse-error recovery that does not cascade.
- "Expected type comes from here" related locations for assignability.
- No info or hint severities exist.

---

## 5. The runtime's own typechecker

Size: `typechecker/` is 85,233 lines in 88 files.

- `infer/`: about 60 files. The largest are `expr.rs` 15,415, `classes.rs`
  5,563, `stmt.rs` 3,976, `generic.rs` 3,849, `predicate_envs.rs` 2,998,
  `narrowing.rs` 2,036, `assignable.rs` 1,988, `narrow_scopes.rs` 1,945,
  `diagnostics.rs` 1,800, `mod.rs` 1,682, `resolve_type.rs` 1,704,
  `literal_freshness.rs` 1,592, `switch_stmt.rs` 1,336, `signatures.rs` 1,254,
  `records.rs` 1,198, `format_definition.rs` 1,120.
- `capture.rs` 2,025; `desugar/` 1,571 (`for_loop`, `for_of`, `do_while`,
  `postfix_incdec`); `type_param_substitution.rs` 2,504; `json_schema.rs` 615;
  `json_strategy.rs` 621.
- `rules/`: about 15,700 lines including 3,014 lines of check-discipline
  tests.

Inference is a single `Inferer` (`infer/mod.rs:107-224`) with these phases:
`populate_prelude`, `populate_type_registry`, `populate_imports`,
`signatures`, `infer_global_variables`, `infer_functions`, `infer_classes`,
`collect_exports`, `check_typed`, `shapes::collect`. Type-level and TS-like
diagnostics (assignability, arity, unresolved names, narrowing, excess
properties, literal freshness, variance, generic inference) are emitted
during inference with Submilli wording and no TS codes.

### 5.1 Post-check rules (`typechecker/rules/`; order in `run_rules`, `rules/mod.rs:118-137`)

| Rule (lines) | Checks | Inputs | Severity | TS-equivalent? |
|---|---|---|---|---|
| `missing_return` (563) | function, method, getter or closure falls off the end without a value when its return type excludes `undefined`; getter must return | TypedAst, `TypeDeclarations` (enum exhaustiveness via `control_flow`) | Error | Yes: TS2366 / TS7030 |
| `unreachable` (135) | statement after a block statement that always returns or throws: "unreachable code" | TypedAst, decls | Error | Yes: TS7027 (as with `allowUnreachableCode: false`) |
| `return_outside_function` (121) | top-level `return` ("wrap the body in a function ...") | TypedAst | Error | Yes: TS1108 |
| `fallthrough` (162) | every non-final case body must end with `break`/`return`/`throw`/`continue` | TypedAst, decls | Error | Partly (TS7029 under `noFallthroughCasesInSwitch`; Submilli always errors) |
| `definite_assignment` (182) | non-optional field without an initializer not assigned on all constructor paths | TypedAst | Error | Yes: TS2564 (`strictPropertyInitialization`) |
| `super_call` (258) | subclass constructor calls `super(...)` on every path, before any `return` | TypedAst | Error | Stricter than TS2377 / TS17009 |
| `main_required` (72, scripts only) | missing `main`, `main` with parameters, duplicate `main` | TypedAst | Error | Submilli-only |
| `doc_consistency` (630) | `@param` names, order and coverage, `@returns` on void or properties, unknown tags | TypedAst + `DocComment`s | Warning | Submilli-only |
| `capability_consistency` (856) | `@capability` tags against `check()` calls of `submilli:security`: literal capability string, binding keys present, extra or missing tags | TypedAst, decls, `check_calls` | Error / Warning | Submilli-only |
| `exported_signature_types` (340, packages) | exported symbol uses a private (non-exported) type, per module and package | `ModuleSymbols`, `PD`, exports | Error | Like TS4xxx declaration-emit privacy errors |
| `exported_docs` (124, packages) | exported symbol or interface member without a doc comment | TypedAst, `PD`, exports | Warning | Submilli-only |
| `check_discipline/` (about 4,900 + tests, packages) | values that reach `check()` must be read once (TOCTOU): re-reads, reads in loops, captures, passing a caller value on after the check, conditional multi-source | TypedAst | Warning | Submilli-only (security) |

Shared infrastructure: `body_walk.rs` (378), `control_flow.rs` (312),
`declarations.rs` (857), `check_calls.rs` (480).

Package-only analyses outside `rules/`:

- `compile_capabilities` (225) plus `capability_derivation.rs` (869): derives
  `required_capabilities` and warnings, such as unresolved HTTP host.
- `authority.rs` (3,084): builds `AuthorityMap`, the call graph for security
  review. See `plans/sub-1427-compiler-assisted-review.md`, which removes
  proof statuses and adds `checks`.

Submilli-only diagnostics at inference level include:

- `any` rejected (parser);
- `delete`, `Date`, `WeakMap` and `WeakSet` rejected (`infer/expr.rs:1131-1155,
  1819`; `resolve_type.rs:505-525`);
- `==`/`!=` against `null`/`undefined` is an error (`language.md:110`);
- mandatory return types on declarations and methods;
- `let x: T;` requires an initializer unless `T` admits `undefined`;
- `main` in a package is an error (`diagnose_package_main_since`);
- unresolved generic `Record` keys;
- tuple index writes ("indexed write on tuple not supported",
  `infer/stmt.rs:1832`);
- `as` to class types not yet supported (`infer/expr.rs:11618`);
- JSON.stringify replacers;
- generic `super.m()`;
- postfix operators on accessors.

---

## 6. Language features: executable versus rejected

Sources: AST and token enums (`ast.rs`, `token.rs`), parser messages, infer
messages, `llm-prompt.md:103-138`, `docs/part-6-reference/language.md`,
conformance `typescript/EXCLUDED.md` (3,816 entries, 1,689 "not
supported"), and probes with `submilli 0.3.0`.

**Executable** (has TypedAst and codegen support):

- Values and operators:
  - number, bigint (no `>>>`; no mixing with number), string (UTF-16), boolean,
    null, undefined;
  - regex literals (Rust `regex` engine, compiled size at most 1 MiB);
  - template literals (untagged);
  - all binary operators including `**`, bitwise and shift operators and
    their compound assignments, `in` (narrowing), `instanceof` (classes),
    `??`, value-returning `&&`/`||` with JS truthiness;
  - ternary; optional chaining (field, index, call, method, `!` step);
  - postfix `++`/`--`; `typeof`; `void`; `x!` (runtime checked); `as`
    (runtime-checked structural cast).
- Declarations:
  - `let`/`const`; top-level and nested `function` declarations (nested
    become closures); arrow functions and function expressions (non-generic);
  - closures with by-reference capture and per-iteration `let` boxes;
  - default, optional and rest parameters; parameter properties.
- Destructuring:
  - array and object patterns in `let`/`const` and parameters, including
    object rest;
  - array patterns in `for-of`;
  - spread in arrays and objects (not in call arguments: spec.md:975); computed string keys in
    object literals; object-literal method shorthand.
- Classes:
  - top level only; single `extends` (including generic parents and built-in
    `Error` subclasses); `implements`; fields with `readonly` and `?`;
  - `public`/`private`; instance getters and setters; static methods and
    fields; `super(...)` and `super.m()`; generic classes and methods;
  - nominal `instanceof`; inheritance chain at most 62.
- Types:
  - interfaces (data and methods, optional methods, string index
    signatures); number and string enums (not mixed); type aliases including
    recursive ones;
  - generics; unions; literal types; tuples with optional elements; readonly
    arrays and tuples;
  - `Record<K, V>`; `keyof` (limited); `typeof` type queries; type
    predicates (`x is T`).
- Control flow:
  - `if`, `while`, `do-while`, `for`;
  - `for-of` over arrays, `Iterator<T>`, `Iterable<T>`, Map and Set;
  - `switch` (no fallthrough; exhaustiveness);
  - unlabeled `break`/`continue`; `return`; `throw` (an `Error` value);
  - `try`/`catch`/`finally`, including Submilli's **multiple typed catch
    clauses** `catch (e: Sub) {} catch (e: Base) {}`.
- Built-ins: Map, Set, Uint8Array, TextEncoder/TextDecoder, Temporal, Math,
  JSON (as intrinsics), Error classes. The iterator protocol is Submilli's
  own: prelude `Iterable<T> { iterator(): Iterator<T> }` and `Iterator<T> {
  next(): IteratorResult<T>; close?(): void }`, VTable dispatch
  (`runtime/prelude/iterator/mod.rs:721-800`). There is no `Symbol.iterator`.
- Imports:
  - named, namespace and default imports;
  - `export`, and `export { x } from './m'`;
  - relative module imports inside a package (cycle diagnostics);
  - `submilli:*`, `@org/pkg` and `@mcp/<server>`.
  - Calls into stdlib, packages and MCP return synchronously.

**Rejected**, and where:

| Feature | Where | Message |
|---|---|---|
| `async`/`await`, `Promise`, `setTimeout` | No token or AST node. Parser treats `async`/`await` as identifiers, so you get "expected `;` after expression" (0.3.0 probe); `Promise` resolves to "unknown type `Promise`" / "unresolved identifier `Promise`" | Generic |
| Generators (`function*`, `yield`) | Parser: "expected function name"; `yield` is in `STRICT_MODE_RESERVED_WORDS` (`parser.rs:6284`) | Generic |
| `var` | No token; "expected `;` after expression" | Generic |
| Labeled statements | No AST node; "expected `;` after expression" | Generic |
| `for-in` | Not parsed ("`const` declaration requires an initializer", ...) | Generic |
| Prefix `++x` / `--x` | `token.rs` ("Postfix-only (no prefix `++x`)"); "expected expression" | Generic |
| Comma operator | `parse_expression` is assignment-level only | Generic |
| Class expressions; classes not at top level | "expected expression"; "a `class` must be declared at the top level of the module" (`parser.rs:726`) | Specific for nested |
| `abstract`, `protected`, static accessors, static blocks, `#private` | `parser.rs:814, 805, 838`; `#` gives "unexpected character `#`" | Specific (except `#`) |
| Getters and setters in object literals; computed methods | "expected `,` or `}`"; `parser.rs:5526` | Partial |
| Generic function expressions or arrows; generic call signatures in interfaces; construct signatures | `parser.rs:4554, 1277, 3926` | Specific |
| `any` | `parser.rs:3151, 3306` | Specific + help |
| `delete` | `infer/expr.rs:1819` | Specific + help |
| `Symbol`, `Proxy`, `Reflect`, `Date`, `WeakMap`, `WeakSet`, `Intl`, other typed arrays | Unresolved identifiers; `Date`/`WeakMap`/`WeakSet` get specific messages (`infer/expr.rs:1131-1155`, `resolve_type.rs:505-525`) | Mixed |
| `namespace`/`module`/`declare`, decorators, overloads (bodiless signatures), `export default`, side-effect imports, default+named imports | `namespace` is reserved (prompt); "expected `;`"; `parser.rs:1658, 1845, 1815`; overloads give "expected `{`" | Mixed |
| Intersection `&`, conditional types, mapped types, template-literal types, `satisfies`, `unique symbol` | Not in `TypeAnnotationKind`; generic parse errors ("expected `:` after index parameter name" for mapped types) | Generic |
| Nested destructuring; object destructuring in `for-of`; rest elements in tuple types; empty tuples; non-string index keys | `parser.rs:490/608, 2677, 3678, 3798` | Specific |
| Sparse arrays `[1, , 3]` | "expected expression" | Generic |
| Tuple index writes; generic namespace functions; `as` to class types | `infer/stmt.rs:1832`, `namespace_symbol.rs:296`, `infer/expr.rs:11618` | Specific |
| Mixed numeric/string enums; `const enum`/`declare enum` | `parser.rs:1536` | Specific |
| `==`/`!=` with null/undefined | Inference (documented `language.md:110`; not reported by 0.3.0) | Specific |

Runtime-only semantics a compiler must respect:

- `arr[i]` out of range throws `RangeError`.
- `x!` throws `TypeError`.
- `as` validates the structure at run time.
- Missing values are `undefined`, distinct from `null`.
- JSON undefined handling.
- `main` returns the program result; `console` is a separate stream.

---

## 7. Limits and the no-panic policy

`compiler_limits.rs` (139 lines):

| Constant | Value | Meaning |
|---|---|---|
| `COMPILER_STACK_BYTES` | 128 MiB debug, 16 MiB release | thread stack for any compile or phase API (measured peaks 63 MiB / 2 MiB) |
| `MAX_CLOSURE_ARITY` | 255 | closure ABI slots (`checked_closure_arity`) |
| `MAX_TYPE_RESOLUTION_DEPTH` | 256 | nested annotation and alias resolution |
| `MAX_TYPE_NODES` | 1<<16 | nodes in one type |
| `MAX_TYPE_DEPTH` | 512 | depth of one type |
| `MAX_TYPE_WORK` | 1<<24 | per-phase substitution and comparison steps |
| `MAX_INLINE_VALIDATOR_STEPS` | 1<<15 | runtime-check code per cast |
| `MAX_FUNCTION_LOCALS` | 50,000 | Wasm locals per function |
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
- `type_size.rs` (817 lines): `TypeTooLarge::{Allocation, Nodes, Depth,
  NamespaceMetadata, Work}`.
- Exceeding a limit gives `CompilerFailure::Limit`, a located error with a
  help line.

No-panic policy (`AGENTS.md:90-149`):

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

Lints (workspace `Cargo.toml:94-126`): `clippy::all = deny` plus 11 readability
lints at deny. `too_many_lines` and `cognitive_complexity` are a tracked
ratchet with thresholds 100 and 25 in `clippy.toml`.

Panic inventory (`plans/sub-633-panic-inventory.md`, reviewed at PR #141):

- N01-N17: 15 fixed on main; N09 (Tokio blocking pool) and N10 (UUID entropy)
  are accepted limitations.
- Open questions:
  - Q01: native stack for direct runners.
  - Q02: typed-phase payload validation (relevant to an external TypedAst
    producer).
  - Q03: aggregate token and arena memory.
  - Q04: engine transitions.

The server wraps compiles in `compiler_thread::run`, which turns a panic into
`Panicked`. Fallible allocation (`try_reserve`) is widespread in the compiler.

---

## 8. Drift from `submilli-tsc2/docs/runtime-contract.md` (written at 60f2a857)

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
  - `runtime_functions`/`runtime_globals`/`closure_caches` left for codegen.
- Inputs are prelude, host and stdlib `PackageDeclaration`s rather than
  `lib.d.ts`. The global scope must come from the prelude declaration
  (`Dispatch` per interface, `intrinsic` properties, namespaces), and
  dependency declarations must pass `check_type_limits`.
- The TypedAst must not contain intersection, conditional or mapped types, or
  `any`. Every construct in section 6 that the runtime cannot run must be
  rejected with a diagnostic.
- Codegen trusts the AST (Q02). Shape errors surface as `Internal` failures,
  so the new compiler must meet every pre-resolution item in section 2.6.
- Diagnostics must project onto `Diagnostic{severity, span, message, help,
  notes}`. Adding a `code` field needs an upstream change, and so does
  carrying `help` in server JSON.
