# Interventions in the pin's code

The crates ported from the pin (`submilli-tsc-checker`, `submilli-tsc-binder`,
`submilli-tsc-syntax`, `submilli-tsc-program`) keep TypeScript's algorithms
(AGENTS.md "Refactor boundary", `docs/refactor-rules.md`). A Submilli rule
belongs in the layer after the check (`docs/refactor-rules.md` §6): that layer
reads the syntax, the recorded facts and checker queries, and only adds
diagnostics. A change to the ported code is an **intervention**, allowed only
where the layer cannot do the job (D-231):

- a `model` or `relax` row of `docs/divergences.md` with an operator decision,
  which changes a type the pin computes;
- a rule the layer truly cannot express;
- a recording point the lowering reads (`docs/refactor-rules.md` §5).

Each intervention is surgical:

- the smallest change, at one site;
- active in `submilli` mode only, so `pin` mode stays byte-identical and the
  floor proves it;
- marked at the site by a comment
  `SUBMILLI INTERVENTION (<decision or O-row>): <what changes and why>; Go: <file.go:function>`;
- listed below, one row per marker.

A re-port onto a newer ts-rust or typescript-go finds each site from this
table and applies it again. The `interventions` stage of `scripts/check.sh`
(`scripts/check-interventions.py`) fails when a file's markers and its rows
here differ, by count, for any decision. A change to the ported crates
without a marker and a row is a major review finding.

The policy dates from D-231 (2026-11-15). PRF-000 audited the ported crates
for earlier Submilli code (D-854): the checker's declarations of its
`profile` and `typed_facts` modules and two `Checker` fields, the cache of
`hook_prelude_import_noop` and the typed facts' table, were unmarked and are
listed below. The rest is the pin's own mechanism, which needs no marker:
the product resolver enters through the pin's `CreateModuleResolver`
(`ProgramOptions::create_module_resolver`, `compiler/program.go`) and a
parse loads no module through `SkipModuleResolution`; the prelude's global
scope is a set of library files the pin's host reads; and the profile
option, `CompilerOptions::profile` (D-143), is a field of the core crate's
options, which this table's stage does not scan.

An intervention may reach the AST's schema, which `submilli-tsc-core` generates
(`tools/ts_ast_codegen/spec/ast.json`, `ast_generated.rs`; the stage scans the
four crates above, not those): PRF-012's `TryStatement` member
`LaterCatchClauses` (D-792) is recorded in `tools/ts_ast_codegen/spec/PROVENANCE.md`,
and its readers in the syntax crate are the rows below.

## Interventions

| Marker | File | Site | What it changes | Go |
|---|---|---|---|---|
| D-230 | `crates/submilli-tsc-checker/Cargo.toml` | `[features] test-support` | A feature, off in the product, for the audit of the typed facts (each record keeps what its check got from the node's operands) | — |
| D-230 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | module documentation | The module is Submilli's (INT-004, D-156); the table follows the checks in progress, so that a node and its operands are of one check. No type or diagnostic changes, nothing in `pin` mode | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `TypedFacts` fields `frames`, pending records | The checks in progress, and their records not yet in the table | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::enter_expression` | New: the table is told that a check starts | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::record_expression` | The recording point takes the token from the check's start, and the table decides whether and when the record is made | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::pinning` | New: a returned expression's record is pinned to the check that gave its function's return type | `checker.go:checkAndAggregateReturnExpressionTypes` |
| D-235 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `TypedFacts::mixed_records` | New, `test-support` only: every record of another check than an operand's, not only the first, so the lowering of a program with errors holds to D-230 the records no error covers, which are those it reads (INT-026). No type, diagnostic or record changes | `checker.go:checkExpressionEx` |
| D-238 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `TypedFacts` field `walks`, struct `FlowWalk` | New, `test-support` only: the walk record, how each reference's flow walk from its own flow node started (declared type, initial type, flow container), for the detector of the loop cause (INT-027). No type, diagnostic or record changes; nothing in the product | `checker/flow.go:getFlowTypeOfReferenceEx` |
| D-238 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `TypedFacts::note_walk`, `walk_of` | New: the walk record's two functions; `note_walk` keeps nothing without `test-support` or outside `submilli` mode, `walk_of` is then `None` | `checker/flow.go:getFlowTypeOfReferenceEx` |
| D-238 | `crates/submilli-tsc-checker/src/checker/flow/walk.rs` | `get_flow_type_of_reference_ex` | Notes the walk of a reference from its own flow node in the walk record (`note_walk`), before the walk; the walk is unchanged | `checker/flow.go:getFlowTypeOfReferenceEx` |
| D-243 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::note_access_declared` | New: the check in progress of a property or element access that is read keeps the type of the member or element it reads before the flow walk, which its record gives as `declared` (frame fields; `record_expression` and `expression_facts` pass them on, and an element access's record also gives the property its key resolved to as `symbol`); nothing in `pin` mode | `checker/checker.go:getFlowTypeOfAccessExpression` |
| D-313 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::note_reference_declared` | New: the check in progress of an identifier keeps the type of the symbol it names before narrowing (`getTypeOfSymbol`), which its record gives as `declared` where the symbol's links hold no type of a parameter declared with one (a parameter of a context-sensitive function, INT-046; `recorded_reference`, `is_declared_with_a_type`); nothing in `pin` mode | `checker/checker.go:getNarrowedTypeOfSymbol` |
| D-243 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::note_access_narrowed` | New: the check in progress of an element access whose key names a property notes that the flow walk narrowed that property's read (`narrowed_inside` of its record); nothing in `pin` mode | `checker/checker.go:getPropertyTypeForIndexType` |
| D-243 | `crates/submilli-tsc-checker/src/checker/expressions/property_access.rs` | `get_flow_type_of_access_expression` | Calls `note_access_declared` with `prop_type` for a read, and for a compound assignment's or an update's target (D-277; not the target of `=` or of a logical assignment), before the walk; the walk and the type are unchanged | `checker/checker.go:getFlowTypeOfAccessExpression` |
| D-313 | `crates/submilli-tsc-checker/src/checker/expressions/identifiers.rs` | `get_narrowed_type_of_symbol` | Calls `note_reference_declared` with the symbol's type, before the narrowing of a destructured binding element; the type is unchanged | `checker/checker.go:getNarrowedTypeOfSymbol` |
| D-243 | `crates/submilli-tsc-checker/src/checker/types/indexed_access.rs` | `get_property_type_for_index_type` | Calls `note_access_narrowed` where the flow walk's type of the property differs from the property's; the type is unchanged | `checker/checker.go:getPropertyTypeForIndexType` |
| D-392 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `TypedFacts` field `check_over` | New: whether the program's check is over; once it is, a check from outside its parent's records nothing of a node with any record (`enter`), so a question asked after the check (the lowering's, the rules') keeps the program's records (I-290). No type or diagnostic changes, nothing in `pin` mode | `checker.go:checkExpressionEx` |
| D-392 | `crates/submilli-tsc-checker/src/checker/typed_facts.rs` | `Checker::settle_typed_facts` | New: called by the product once the program's check is over (`front_end::check`, before the rules after the check and the lowering) | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/types/return_types.rs` | `check_and_aggregate_return_expression_types` | The check of a returned expression goes through `pinning` (the same call, the same type) | `checker.go:checkAndAggregateReturnExpressionTypes` |
| D-230 | `crates/submilli-tsc-checker/src/checker/expressions/entry.rs` | `EnteredExpression.facts` | The token that pairs a check's end with its start | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/expressions/entry.rs` | `enter_check_expression` | Calls `enter_expression`, which returns at once in `pin` mode | `checker.go:checkExpressionEx` |
| D-230 | `crates/submilli-tsc-checker/src/checker/expressions/entry.rs` | `exit_check_expression` | Gives the recording point the token from the check's start | `checker.go:checkExpressionEx` |
| D-143 | `crates/submilli-tsc-checker/src/checker/mod.rs` | `pub mod profile` | New: the profile hooks' module declared and re-exported (PRF-000's audit) | — |
| D-156 | `crates/submilli-tsc-checker/src/checker/mod.rs` | `pub mod typed_facts` | New: the typed facts' module declared and re-exported (PRF-000's audit) | — |
| O-110 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `prelude_import_noops` | New: the cache of `hook_prelude_import_noop`'s answer per import declaration, empty in `pin` mode (PRF-000's audit) | — |
| O-110 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | The cache starts empty | `checker/checker.go:NewChecker` |
| D-156 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `typed_facts` | New: the typed facts' table, which records only in `submilli` mode (PRF-000's audit) | — |
| D-156 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | The table starts empty, recording in `submilli` mode only (`TypedFacts::new`) | `checker/checker.go:NewChecker` |
| D-231 | `crates/submilli-tsc-checker/src/checker/profile.rs` | module documentation | The profile hooks' module is Submilli's (INT-013, D-143); its hooks are inert in `pin` mode | — |
| O-74 | `crates/submilli-tsc-checker/src/checker/symbols/aliases.rs` | `get_target_of_module_default` | `hook_default_import_namespace`: a package's synthetic default is its namespace (row `default-import-namespace`, `relax`) | `checker.go:getTargetOfModuleDefault` |
| O-110 | `crates/submilli-tsc-checker/src/checker/symbols/aliases.rs` | `get_target_of_alias_declaration` | `hook_prelude_import_noop_target`: a forgiven prelude import's names alias the globals (row `prelude-import-noop`, `relax`) | `checker.go:getTargetOfAliasDeclaration` |
| O-110 | `crates/submilli-tsc-checker/src/checker/declarations/modules.rs` | `check_import_declaration` | `hook_prelude_import_noop`: a forgiven import's specifier is not resolved | `checker.go:checkImportDeclaration` |
| O-96 | `crates/submilli-tsc-syntax/src/frontend/parser/utilities.rs` | `SourceFileParseOptions` field `grammar`, enum `Grammar` | New: the grammar a file is parsed in, the pin's by default; `Grammar::Submilli` takes several catch clauses of a `try` (row `typed-multi-catch`, PRF-012, D-792) | `ast/parseoptions.go:SourceFileParseOptions` |
| O-96 | `crates/submilli-tsc-syntax/src/frontend/parser/statements.rs` | `parse_try_statement` | In `Grammar::Submilli`, the catch clauses after the first are parsed into the statement's `later_catch_clauses`; the pin's grammar parses one | `parser/parser.go:parseTryStatement` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/fields.rs` | `Node::later_catch_clauses` | New: the reader of the `TryStatement` field `LaterCatchClauses` (`tools/ts_ast_codegen/spec/ast.json`, generated into `submilli-tsc-core`'s `ast_generated.rs`), empty in `pin` mode | `ast/ast_generated.go:TryStatement` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/factory_statements.rs` | `new_try_statement` | Takes the later catch clauses (an empty list in `pin` mode, stored as none) | `ast/ast_generated.go:NewTryStatement` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/update.rs` | `update_try_statement` | Takes and compares the later catch clauses | `ast/ast_generated.go:UpdateTryStatement` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/clone.rs` | `clone_try_statement` | Clones the later catch clauses with the rest | `ast/ast_generated.go:(*TryStatement).Clone` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/visitor.rs` | `visit_each_child_try_statement` | Visits the later catch clauses after the first | `ast/ast_generated.go:(*TryStatement).VisitEachChild` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/node.rs` | `walk_children` (`TryStatement`) | The later catch clauses are children after the first, before the `finally` | `ast/ast_generated.go:(*TryStatement).ForEachChild` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/node.rs` | `subtree_facts_of_data` (`TryStatement`) | The later catch clauses' subtree facts are the statement's too | `ast/ast_generated.go:(*TryStatement).computeSubtreeFacts` |
| O-96 | `crates/submilli-tsc-syntax/src/ast/file_info.rs` | `resolve_lazy_js_doc` | A JSDoc comment is parsed in the pin's grammar (it holds no `try`) | `ast/parseoptions.go:SourceFileParseOptions` |
| O-96 | `crates/submilli-tsc-syntax/src/printer/statements.rs` | `emit_try_statement` | Prints the later catch clauses after the first, the `finally` after the last | `printer/printer.go:emitTryStatement` |
| O-96 | `crates/submilli-tsc-syntax/src/printer/name_generation.rs` | `generate_names` (`TryStatement`) | The later catch clauses' names too | `printer/namegenerator.go:generateNames` |
| O-96 | `crates/submilli-tsc-program/src/frontend/compiler/file_loader.rs` | `parse_source_file` | A program checked in `submilli` mode parses its files in `Grammar::Submilli` | `compiler/fileloader.go:parseSourceFile` |
| O-96 | `crates/submilli-tsc-binder/src/binder/flow_graph.rs` | `bind_try_statement` | Each later catch clause is bound from the flow where the first starts (the `try`'s exception label) and joins the statement's normal exit; an error no clause binds leaves by the exception label's antecedent, as before | `binder/binder.go:bindTryStatement` |
| O-96 | `crates/submilli-tsc-checker/src/checker/statements/control_flow.rs` | `check_try_statement` | Checks each later catch clause as the first (`check_catch_clause`) | `checker/checker.go:checkTryStatement` |
| O-96 | `crates/submilli-tsc-checker/src/checker/statements/control_flow.rs` | `check_catch_clause` | `hook_catch_clause_class`: an annotation of a class derived from the global `Error` is no TS1196 | `checker/checker.go:checkCatchClause` |
| O-96 | `crates/submilli-tsc-checker/src/checker/types/of_symbols.rs` | `get_type_for_variable_like_declaration` | `hook_catch_clause_class`: such an annotation is the variable's type (the pin's error type otherwise) | `checker/checker.go:getTypeForVariableLikeDeclaration` |
| O-19 | `crates/submilli-tsc-checker/src/checker/types/of_symbols.rs` | `get_type_for_variable_like_declaration` | `hook_catch_binding_error`: an unannotated catch variable is the global `Error`'s instance type (row `catch-binding-error`, D-794) | `checker/checker.go:getTypeForVariableLikeDeclaration` |
| O-19 | `crates/submilli-tsc-checker/src/checker/expressions/identifiers.rs` | `check_identifier` | `hook_catch_variable_initialized`: a catch variable is assigned by its clause (no TS2454 at a read of an `Error`-typed one) | `checker/checker.go:checkIdentifier` |
| O-95 | `crates/submilli-tsc-checker/src/checker/types/iteration.rs` | `get_iteration_types_of_iterable` | `hook_iteration_cache_flags`: the cache key keeps a spread's iteration apart from a destructuring's (row `named-iterator-protocol`, D-797) | `checker/checker.go:getIterationTypesOfIterable` |
| O-95 | `crates/submilli-tsc-checker/src/checker/types/iteration.rs` | `get_iteration_types_of_iterable_worker` (a union) | `hook_mixed_iteration_protocols`: a `for…of` of a union of an `Iterator` value and another iterable has no iteration types | `checker/checker.go:getIterationTypesOfIterableWorker` |
| O-95 | `crates/submilli-tsc-checker/src/checker/types/iteration.rs` | `get_iteration_types_of_iterable_worker` (sync) | `hook_named_iterator_protocol`: where the pin finds no `[Symbol.iterator]`, a `for…of`'s or a spread's `Iterator` value or value with `iterator()` is iterated by the named protocol | `checker/checker.go:getIterationTypesOfIterableWorker` |
| D-827 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `untruncated_type_text` | New: the bytes of type text the checker printed in full by `noErrorTruncation` (DIA-001) | `checker/checker.go:Checker` |
| D-827 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | The count starts at 0 | `checker/checker.go:NewChecker` |
| D-827 | `crates/submilli-tsc-checker/src/checker/display/printing.rs` | `type_to_string_ex` | In `submilli` mode, `noErrorTruncation` prints a type in full while the checker has printed less than 1 MiB of types in full (`profile::may_print_in_full`), and counts what it prints so (`note_printed_in_full`); after, the pin's default length. `pin` mode and the `NO_TRUNCATION` flag are unchanged | `checker/printer.go:typeToStringEx` |
| O-10 | `crates/submilli-tsc-checker/src/program.rs` | `get_diagnostics_with_preceding_directives` | In `submilli` mode a diagnostic a `// @ts-ignore` or `// @ts-expect-error` covers is kept, the directive still marked used (so TS2578 is the pin's); the function takes the program for its mode (row `suppression-directives`, PRF-002) | `compiler/program.go:getDiagnosticsWithPrecedingDirectives` |
| O-10 | `crates/submilli-tsc-checker/src/program.rs` | `can_include_bind_and_check_diagnostics` | In `submilli` mode a `// @ts-nocheck` does not skip its file's check (row `suppression-directives`, PRF-002) | `compiler/program.go:canIncludeBindAndCheckDiagnostics` |
| D-231 | `crates/submilli-tsc-checker/src/checker/profile/held_arrays.rs` | module documentation | The analysis of which arrays declared empty a reference off row `no-evolving-any`'s closed lists holds (D-884) is Submilli's, a part of the profile hooks' module (row `no-evolving-any`, PRF-015) | — |
| O-177 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `held_evolving_arrays` | New: by source file, the variables declared empty, or of no initializer, `null` or `undefined` (an evolving array by an assignment), that a reference off row `no-evolving-any`'s closed lists holds (D-884; `profile::hook_held_evolving_array`, `hook_held_evolving_assignment`); empty in `pin` mode (PRF-015, D-881) | `checker/checker.go:Checker` |
| O-177 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | None found yet | `checker/checker.go:NewChecker` |
| O-177 | `crates/submilli-tsc-checker/src/checker/types/of_symbols.rs` | `get_type_for_variable_like_declaration` (an empty array literal's initializer) | In `submilli` mode an array declared empty that a reference off row `no-evolving-any`'s closed lists holds (D-884) is declared `unknown[]` instead of `autoArrayType` (`hook_held_evolving_array`, row `no-evolving-any`, PRF-015, D-881) | `checker/checker.go:getTypeForVariableLikeDeclaration` |
| O-177 | `crates/submilli-tsc-checker/src/checker/flow/walk.rs` | `get_type_at_flow_assignment` (an empty array literal assigned to a variable of `autoType`) | In `submilli` mode the assignment of `[]` to a variable TypeScript types by its assignments (`let x;`, `let x = null`) that a reference off row `no-evolving-any`'s closed lists holds (D-884) is `unknown[]` instead of an evolving array (`hook_held_evolving_assignment`, row `no-evolving-any`, PRF-015, D-881) | `checker/flow.go:getTypeAtFlowAssignment` |
| O-05 | `crates/submilli-tsc-checker/src/checker/expressions/identifiers.rs` | `check_identifier` (a read of `autoType` or `autoArrayType` the flow walk cannot type) | In `submilli` mode, before the pin's TS7034 and TS7005, the read is of the operator's fallback: `unknown[]` for an array, except the read an element's assignment of a key of no number type writes through (`xs["0"] = v`, a write the walk does not take); for a `let` (not a `var`, whose assignments the pin does not mark) of no initializer, or of `null` or `undefined`, that nothing assigns after its declaration, `undefined` or `null`; else the pin's errors (`hook_undetermined_evolving`, row `no-evolving-any`, PRF-015, D-881) | `checker/checker.go:checkIdentifier` |
| O-11 | `crates/submilli-tsc-checker/src/checker/flow/narrowing.rs` | `narrow_type_by_equality` | `hook_loose_eq_as_strict`: in `submilli` mode `==` and `!=` narrow as `===` and `!==` (row `loose-eq-as-strict`, PRF-003, D-887), but against a value all `null` and `undefined` (row `eq-null`'s comparison, rejected after the check) | `checker/flow.go:narrowTypeByEquality` |
| O-11 | `crates/submilli-tsc-checker/src/checker/flow/narrowing.rs` | `narrow_type_by_optional_chain_containment` | `hook_loose_eq_as_strict`, as above, for `o?.x == v` (the value's type is computed before the operator's flags, which read it) | `checker/flow.go:narrowTypeByOptionalChainContainment` |
| O-131 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `primitive_object_types` | New: by object type, what it is to a `number`, `string`, `boolean` and `bigint` (assignable, a common property, weak; while the relation runs, the relation's structural step and the type-resolution stack's height, a fit asked again then marking the entries above it circular; `profile::primitive_fit`); empty in `pin` mode (row `object-type-truthiness`, PRF-016, D-888, D-893, D-894) | `checker/checker.go:Checker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | None asked yet | `checker/checker.go:NewChecker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `members_resolving` | New: the types whose member resolution is in progress in `submilli` mode, with the type-resolution stack's height when it began; `profile::primitive_fit` relates none of them, a cycle (row `object-type-truthiness`, PRF-016, D-895, D-896) | `checker/checker.go:Checker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | None in progress | `checker/checker.go:NewChecker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/types/resolved_members.rs` | `resolve_structured_type_members_slow` (before the dispatch) | In `submilli` mode, `members_resolving` notes the type, whose members may be partial, and the stack's height (its outermost resolution; row `object-type-truthiness`, PRF-016, D-895, D-896) | `checker/checker.go:resolveStructuredTypeMembers` |
| O-131 | `crates/submilli-tsc-checker/src/checker/types/resolved_members.rs` | `resolve_structured_type_members_slow` (after the dispatch) | The type's members are resolved (row `object-type-truthiness`, PRF-016, D-895, D-896) | `checker/checker.go:resolveStructuredTypeMembers` |
| O-131 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker` field `facts_of_intersection_member` | New: the object member of an intersection whose facts the pin's walk of it is taking, which the hook leaves the pin's (row `object-type-truthiness`, PRF-016, D-897) | `checker/checker.go:Checker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/state.rs` | `Checker::new` | No walk yet | `checker/checker.go:NewChecker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/types/facts.rs` | `intersection_type_facts` (the second walk, an object member) | The walk names the member while it asks `type_facts_slow` of it, so the hook answers the pin's for it: the intersection is related as a whole (row `object-type-truthiness`, PRF-016, D-897) | `checker/checker.go:getIntersectionTypeFacts` |
| O-131 | `crates/submilli-tsc-checker/src/checker/types/facts.rs` | `type_facts_slow` (an object type, after the function arm) | `hook_object_type_truthiness`: in `submilli` mode an object type that a `number`, `string`, `boolean` or `bigint` is assignable to (TypeScript's relation; not an evolving array) has `{}`'s facts (`EmptyObjectStrictFacts`), where the pin's are `ObjectStrictFacts` (row `object-type-truthiness`, PRF-016, D-888, D-893) | `checker/checker.go:getTypeFactsWorker` |
| O-131 | `crates/submilli-tsc-checker/src/checker/types/facts.rs` | `get_intersection_type_facts` (first) | `hook_object_type_truthiness`: in `submilli` mode an intersection of object types that a `number`, `string`, `boolean` or `bigint` is assignable to as a whole (each member related as the relation relates an intersection target) has `{}`'s facts where the caller needs an object's facts, where the pin's are its members' facts combined (row `object-type-truthiness`, PRF-016, D-893) | `checker/checker.go:getIntersectionTypeFacts` |
| O-129 | `crates/submilli-tsc-checker/src/checker/expressions/binary.rs` | `check_binary_like_expression_worker` (`&&`, `&&=`) | `hook_and_falsy_operand`: in `submilli` mode a member of the left operand's type that may be falsy (its facts hold `Falsy`) with no falsy part to the pin (`getDefinitelyFalsyPartOfType` is `never`), and `number`, are kept whole, where the pin's `extractDefinitelyFalsyTypes` drops them or gives `0` (row `and-falsy-operand`, PRF-016, D-888) | `checker/checker.go:checkBinaryLikeExpressionWorker` |
