# Contract divergences

The runtime contract is the compiler API, `PackageDeclaration` and `TypedAst`
(with the types they carry: `Type`, `Diagnostic`, `CompileError`,
`CompilerFailure`, `Span`, `FileId`, `Shape`, `TypeInfoTable`, ...). Here,
"upstream" means the runtime that defines it: `~/git/submilli-public`, crate
`submilli-engine`, at the pinned commit: `88625380` (upstream main on
2026-11-09, D-081, D-126, D-130). The contract crate records the pin
(`crates/submilli-tsc-contract`: `UPSTREAM_COMMIT`, `PROVENANCE.tsv`, D-090;
INT-001 at `ecfff0c7`, INT-012 at `88625380`). The survey in
`docs/runtime-contract.md` was taken at `e983a4f3`, re-surveyed at
`ecfff0c7` (its §10) and moved to the pin (its §11). Moving the pin again
is the operator's call, recorded as a decision. The "Upstream at the pin"
citations of the rows below were taken at `e983a4f3` or `ecfff0c7`, as
each row says; a row's owner re-verifies them at `88625380` before the row
goes to the operator. INT-012's re-pin needed no new row (D-130), and no row
changed status with it.

This repository does not depend on upstream. It keeps its own copy of the
contract (D-022). That copy stays as true to upstream as possible:
**every divergence from upstream is a row in this file, and the operator
approves it before any code depends on it.** This is the one area where the
agent proposes instead of deciding.

## What counts as a divergence

- **Shape:** relative to upstream at the pin, a type, field, variant, method,
  entry point, parameter, return type, error type, trait implementation or
  serialized form that is added, removed, renamed, retyped or given a
  different meaning. A new public item of the contract surface counts as
  added. Private items and crates outside the contract surface do not count.
- **Content (meaning):** with the same shape, a field, side table or name
  that means something else to upstream's back end: another mangling scheme,
  a side table filled with another meaning, a dispatch kind or `Shape` that
  encodes the same thing differently, or another structure of diagnostics
  and failures. Wording of diagnostics is covered by CD-002. A difference
  from what upstream's own front end would produce for the same program (its
  tree, spans, limits, narrowing, or whether it accepts the program) is not
  a contract divergence: this compiler's output is tested on its own, by
  upstream's back end accepting it and the program running correctly
  (D-167).
- **Behavior:** an entry point reporting the same kind of failure as a
  different kind of result: a limit as `Internal`, an internal failure as a
  `CompileError`, a warning as an error. Whether a program compiles is a
  language matter (`docs/divergences.md`, D-127).

Resource limits are not divergences. A budget this compiler places on its
own work (the rendered-declaration budget, depth bounds, step counts), which
fails a compile as `CompilerFailure::Limit` on a pathological input, is of
the kind upstream has itself (`docs/runtime-contract.md` §7) and is no
"success versus `Limit`" difference (the operator's ruling, 2026-11-08, in
conversation, on D-114; recorded by the agent at that request). A limit
that rejects an input both compilers bound alike, or an input of ordinary
size, is still a divergence.

Language differences (what Submilli accepts) are not contract divergences;
they are in `docs/divergences.md` under the ordinary decision policy. When a
language row changes what the contract produces for a program both accept,
that effect is a contract divergence too.

## Workflow

| Status | Set by | Meaning |
|---|---|---|
| `Proposed` | agent | Written with the evidence below. No code may depend on it. The issue that needs it finishes all other work, then stops as `Blocked` naming the row. |
| `Approved` | operator only | Approved as written, or as amended in the Approval column. |
| `Rejected` | operator only | The issue keeps upstream's contract and finds another way, or is re-planned. |
| `Implemented` | agent | Implemented as approved, in the change that implements it, with its test. |

Agents never write `Approved` or `Rejected`, and never edit a row after its
approval except to mark it `Implemented`. `scripts/implement-plan-issue-loop.sh`
stops when a session's changes add either status, and `scripts/check-plan.py`
rejects an `Implemented` row without an approval.

A proposal gives, in its row or a linked note: the upstream definition with
file:line at the pin; the proposed shape or content; why it is needed; the
zero-divergence alternative and why it is worse; and what upstream would
need to adopt it, if anything.

## Divergences

| ID | Area | Upstream at the pin | This compiler | Why, and the zero-divergence alternative | Owner | Status | Approval |
|---|---|---|---|---|---|---|---|
| CD-001 | API: syntax tree | `parse_script` returns `ParsedScript` holding upstream's `ast::Ast` (`compile.rs:102`); `infer`, `infer_with_transitive_checked` and `infer_package_checked` take `&Ast` (`typechecker/infer/mod.rs:64, 89, 306`) | `ParsedScript` holds this compiler's TypeScript syntax tree, and the `infer*` entry points take that tree where upstream takes `&Ast`. Entry-point names, every other parameter, return types and `ParsedScript`'s methods (`external_imports`, `has_errors`, `diagnostics`) stay as upstream | Replacing upstream's parser and AST is the purpose of this compiler. No zero-divergence alternative exists | INT-001 | Implemented | The operator (Doron Somech), 2026-11-07: approved as written, in conversation; entered by the agent at the operator's explicit request. The upstream citations are at `e983a4f3`; at the pin `ecfff0c7` the `infer*` signatures are unchanged (lines 69, 94, 364), and upstream's inference now requires block-local types lifted (`lowered_local_types`), which this compiler's tree does not need (`docs/runtime-contract.md` §10) |
| CD-002 | Diagnostics: content | upstream's own checker wording (for example "field `z` does not exist on `{ x: number; y: number }`"); no codes | Ported checks keep TypeScript's message text (D-013); Submilli rules ported from upstream keep upstream's wording; other Submilli rules use the STC texts of `docs/diagnostics.md`. The `Diagnostic` struct, severity and span semantics are unchanged; hints become `help` lines and related locations become `notes`. Codes are not added to the struct; this compiler's own text and JSON output carry them | A TypeScript checker reports TypeScript's diagnostics, and their text is what the pin's baselines compare. Zero-divergence alternative: reword about 2,200 TypeScript messages into upstream's style, losing the oracle for message text | DIA-001 | Approved | The operator (Doron Somech), 2026-11-07: approved as written, in conversation; entered by the agent at the operator's explicit request. Its content is carried into hints by principle 8 of `docs/diagnostics.md` (D-089) |
| CD-003 | API: options | the entry points take no feature flags and no limit settings | The upstream-named entry points keep their signatures and mean "every flag off, default limits". New entry points `typecheck_checked_with`, `infer_with_transitive_checked_with` and `infer_package_checked_with` take one extra parameter `&CompileOptions { features, limits }` | Feature flags (`docs/divergences.md` §3) need an input. Zero-divergence alternatives: a process-global or thread-local setting (forbidden: no globals), or flags only in this compiler's CLI and never in the API | INT-001 | Rejected | 2026-10-28, operator (review O-48): language flags are Cargo features, so the entry points keep upstream's signatures |
| CD-004 | TypedAst: type operators | `Type` has no mapped, conditional or intersection type (`types.rs:302-462` at `88625380`; re-verified by INT-005). Since `57029ce4` it has `KeyOf(Box<Type>)` and `IndexedAccess { object, index }`, present only while an operand mentions a type parameter, and writes a utility type over a type parameter as the prelude's `AliasRef`; all three lower like a type parameter, in the erased slot (`Type::lowers_to_erased_slot`, `is_type_operator`, `types.rs:819-838`; `codegen/symbol_table.rs:1053-1071`) | Exact shape (INT-005, D-200). Three variants of `Type`, each present only where the checker leaves the type unevaluated, and each lowered as `KeyOf` and `IndexedAccess` are (the erased slot; `is_type_operator` and `lowers_to_erased_slot` answer true; the runtime test is `Representation`; no shape): **(1)** `Mapped { key: String, constraint: Box<Type>, name: Option<Box<Type>>, template: Box<Type>, optional: MappedModifier, readonly: MappedModifier }` with `enum MappedModifier { Keep, Add, Remove }`: tsc's MappedType `{ [K in C as N]: X }` while `C` mentions a type parameter; `key` is the variable `K`, which `name` and `template` name as `Type::TypeVar(key)`; `Add` and `Remove` are `?`/`readonly` and `-?`/`-readonly`. **(2)** `Conditional { check: Box<Type>, extends: Box<Type>, infers: Vec<String>, true_ty: Box<Type>, false_ty: Box<Type> }`: tsc's ConditionalType `C extends E ? X : Y` while `C` mentions a type parameter; `infers` are the names `infer N` declares in `extends`, each a `Type::TypeVar` there and in `true_ty`. **(3)** `Intersection(Vec<Type>)`: tsc's IntersectionType where it normalizes to neither an object type nor a refinement (`T & U`, `string & { brand: true }`, an array or a function with members); at least two members, flat, sorted and deduplicated as a union's are; one that holds a primitive member has that primitive's representation, any other the erased slot. Derives, serde and `Display` (TypeScript's spelling) as the other variants; `type_size` counts and maps their children. Until approved, the lowering resolves every type operator and object intersection that the checker evaluates to a concrete `Type` (`Partial<User>` is an object type under the alias's label; `{ a: number } & { b: string }` one object type; `T & {}` the refinement `Type::Refined`), writes `keyof T`, `T[K]` and a utility type over a type parameter as upstream does, and refuses the three forms above as `not-lowered` (STC0025 "the type `<T>`"; tests `crates/submilli-tsc/tests/lowering_types.rs` `a_type_parameters_refinement_and_what_stays_generic`, `an_intersection_of_object_types_is_the_object_type_of_their_members`). `Awaited`, `InstanceType` and `ConstructorParameters` are no part of the proposal: the global scope declares none of them (D-111), so a program cannot name one | The operator allowed type operators and object intersections wherever sound and asked for the TypedAst to be extended if needed, and documented (review O-50, O-51). A generic function or alias that writes its own mapped or conditional type (`function patch<T>(base: T, change: { [K in keyof T]?: T[K] }): T`, `type Patch<T> = …`) has no other form: its concrete uses are resolved by the checker, but the signature and the alias's declaration keep the generic type, which a `PackageDeclaration` must also carry to a consumer. Zero-divergence alternative: reject every use that stays generic (today's `not-lowered` refusal made permanent), which rejects programs TypeScript accepts. What upstream would adopt: the three variants in `types.rs` with the arms of `KeyOf` wherever a type is walked, displayed, sized or erased (`type_size.rs`, `Display`, `generic.rs` `erase_generic_params`, `symbol_table.rs` `value_type`), and `is_type_operator` true for them; its own front end need not produce them | INT-005 | Approved | The operator (Doron Somech), 2026-11-12: approved as written, the exact shape INT-005 proposed (`Mapped`, `Conditional`, `Intersection`), in conversation; entered by the agent at the operator's explicit request. Upstream issue SUB-2265 asks upstream to add the three variants; this compiler lowers them after the re-pin that brings it, and they stay `not-lowered` until then |
| CD-005 | TypedAst and `PackageDeclaration`: interface inheritance | `TypedTypeDecl::Interface` and `TypeKind::Interface` have no `extends` (`typed_ast.rs`, `package_declaration.rs:20-53`) | Interfaces carry their parent interfaces, so dispatch and `PackageDeclaration` keep the inheritance instead of flattened members; exact shape proposed by INT-005 | The operator allowed `interface A extends B` and chose extending the TypedAst over flattening (review O-72). Zero-divergence alternative: flatten inherited members at lowering | INT-005 | Proposed | |
| CD-006 | `PackageDeclaration`: `protected` | class member visibility has no protected level | A `Protected` visibility for exported class members, so a subclass in another package can use them; exact shape proposed by INT-007 | The operator allowed `protected` (review O-69). Zero-divergence alternative: export `protected` members as public (loses the restriction) or as private (breaks subclasses in other packages) | INT-007 | Proposed | |
| CD-007 | TypedAst: comma and spread arguments | no comma expression; `args.len() == params.len()` with rest packed (`docs/runtime-contract.md` §2.6) | Comma only after INT-012: upstream represents spread arguments since `6deaa4a9` (`call_spread_values`, `tuple_call_spread_sources`, `call_spread_index_reads`; D-127). Only if lowering to `Sequence`/`EffectThen` and packed rest arrays cannot express a case: an extension proposed with that case | The operator allowed both and the TypedAst extension if needed (review O-53, O-54). Zero-divergence alternative: lower everything to existing nodes, which is the first choice | INT-006 | Proposed | |
| CD-008 | TypedAst: Cargo-feature language extensions | no nodes for tagged templates, labels, object-literal accessors, generic closures, class values and construct signatures, rest tuples, mixed enums and reverse mapping, nested classes, intrinsics used as values (template-pattern index signatures left this list: upstream supports them since `aa95aef0`, D-082) | One extension per Cargo feature, compiled only when that feature is on (the default build's contract stays upstream's); each feature's exact shape is proposed as its own row by EXT-001 | The operator put these behind Cargo features, off by default, including their TypedAst extensions (review O-55, O-56, O-62 to O-66, O-68). Zero-divergence alternative: reject them permanently | EXT-001 | Proposed | |
| CD-009 | TypedAst: `delete` of an optional property | no `delete` expression; the runtime has no field removal | A node for `delete o.p` on an optional property, and runtime support to make the field absent; exact shape proposed by the owner issue | The operator allowed `delete` on optional properties (review O-77). Zero-divergence alternative: reject `delete` (the runtime's rule) | INT-006 | Proposed | |
| CD-010 | TypedAst: tuple element writes | indexed writes into tuples are rejected (`typechecker/infer/stmt.rs:1832`); `AssignIndex` covers arrays and records | Indexed writes into a tuple with a literal index, and codegen support; exact shape proposed by INT-006 | The operator allowed tuple element writes and the TypedAst extension (review O-90). Zero-divergence alternative: reject them (the runtime's rule) | INT-006 | Proposed | |
| CD-011 | TypedAst: side-effect imports | upstream rejects `import "./x"`; package modules initialize in topological order | Only if the existing module initialization cannot express a side-effect-only import: an extension proposed with the case | The operator allowed side-effect imports (review O-91). Zero-divergence alternative: treat the import as an ordinary dependency edge, which is the first choice | INT-006 | Proposed | |

## Expected proposals

Places where later issues are likely to need a row. Each is proposed by its
owner issue when it knows the exact shape, not before.

- Diagnostic codes or machine-applicable edits inside upstream's
  `Diagnostic` (DIA-002 to DIA-004), if the runtime's consumers should see
  them rather than only this compiler's own output.
- Overloaded exports in `PackageDeclaration` (`ValueKind::Function` has one
  signature) before the `OVERLOADS` flag can lower.
- Generator objects in the `TypedAst` before the `GENERATORS` flag can lower.
- Any difference INT-004 to INT-007 find between our output and upstream's
  for the same program.
