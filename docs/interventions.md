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

The policy dates from D-231 (2026-11-15). Earlier Submilli code in the ported
crates beyond the sites below (the profile option, the prelude's global
scope, the product resolver's entry points) is marked and listed by PRF-000,
which audits the ported crates against the pin.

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
| D-231 | `crates/submilli-tsc-checker/src/checker/profile.rs` | module documentation | The profile hooks' module is Submilli's (INT-013, D-143); its hooks are inert in `pin` mode | — |
| O-74 | `crates/submilli-tsc-checker/src/checker/symbols/aliases.rs` | `get_target_of_module_default` | `hook_default_import_namespace`: a package's synthetic default is its namespace (row `default-import-namespace`, `relax`) | `checker.go:getTargetOfModuleDefault` |
| O-110 | `crates/submilli-tsc-checker/src/checker/symbols/aliases.rs` | `get_target_of_alias_declaration` | `hook_prelude_import_noop_target`: a forgiven prelude import's names alias the globals (row `prelude-import-noop`, `relax`) | `checker.go:getTargetOfAliasDeclaration` |
| O-110 | `crates/submilli-tsc-checker/src/checker/declarations/modules.rs` | `check_import_declaration` | `hook_prelude_import_noop`: a forgiven import's specifier is not resolved | `checker.go:checkImportDeclaration` |
