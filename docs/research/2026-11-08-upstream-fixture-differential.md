# Upstream's fixture programs against this compiler (2026-11-08)

> **Note (2026-11-10, INT-015, D-170, D-171).** This note compares
> acceptance with upstream's front end, which is no reference for what this
> compiler accepts (D-167): a difference from it is neither a finding nor a
> divergence, and D-127 governs the language (TypeScript's semantics; a row
> only for a Submilli spec rule, a runtime gap or TypeScript's
> unsoundness). Its index entry, I-047, is deleted, and the records it
> extended keep only what has a reason of its own (the work item
> `docs/work-items/INT-015.md`, rows 44 to 52). The proposals of Part 2
> are input for PRF-011, which classifies each against the spec, the
> runtime's back end and TypeScript's soundness before any becomes a row;
> none is a row or an owner's commitment until then. The text below is
> kept as it was found.


Found by the INT-002 review, round 11, and triaged afterwards. The reviewer
ran upstream's 514 single-file interpreter fixtures
(`crates/interpreter/tests/fixtures/` of `~/git/submilli-public` at the pin
`ecfff0c7`) through this compiler's API with the runtime's real declarations
and compared acceptance with upstream's front end: 291 fixtures that
upstream accepts get an error here (`FALSE-ERR`), 222 that upstream rejects
are accepted here (`ACCEPTED-NEG`), and one reports an unlocated TS2318. The
triage below maps every one to an existing record or to a group no record
covers. It was done with read-only subagents and spot-checked, not
re-derived line by line: a claim about the pin's behavior marked "the same
(CLI)" was read from the built command line of `pin` mode, which uses the
bundled `lib`, not the prelude; F23 and the `Map` rows differ for that
reason.

None of the differences is caused by INT-002's renderer except where the
records say so (I-043, I-045, I-046); the rest are the pin's checker against
upstream's, which the PRF and INT issues close one rule at a time.
`docs/issues.md` I-047 points here. **Nothing in the second part is a row of
`docs/divergences.md` yet:** each entry is a proposal for the owner issue,
which writes its row, test and (for `relax` and `model`) decision when it
implements the rule. Where a group extended an existing record, the
extension was made in the record (I-029, I-036, I-046, `script-export`,
`typed-multi-catch`, sections 7, 14 and 15 of `docs/divergences.md`).

# Part 1. Triage

Paths below are relative to `crates/interpreter/tests/fixtures/` of `~/git/submilli-public`.
Records are those of `docs/divergences.md` (row ids), `docs/issues.md` (I-0xx), `docs/decisions.md`, `docs/plan.md`.

## Method and caveats

- The reviewer's `probe_fix.rs` kept only the first 3 messages of each fixture, so a fixture could hide other causes. I re-ran the same test from a copy (`triage/repo`, `triage/ptarget`; the reviewer's copy is untouched) with every message kept and the parser's messages spelled out: same 291 FALSE-ERR, 222 ACCEPTED-NEG and 1 GLOBALTYPE. Full output: `triage/fixfull.txt`. Fixtures extracted to `triage/fx`.
- Harness artifacts, which are not language differences:
  - Upstream runs a directory holding `lib.ts` or `lib.subm` as one multi-module package (`tests/fixtures.rs:1546`, `collect`); the probe only treats `packages.manifest` as a package, so it checked each file alone. 24 FALSE-ERR and 59 ACCEPTED-NEG fixtures are in such directories. For FALSE-ERR this gives `Cannot find module './util'` (23). For ACCEPTED-NEG the verdict is by the rule the package tests.
  - `// expect-error-count: 0` is a positive fixture; the probe counted it as negative (11 ACCEPTED-NEG).
- Each fixture was assigned by message (FALSE-ERR) or by its header comment and upstream's expected text (ACCEPTED-NEG); about 60 fixtures were read, and the CLI of the reviewer's build (`submilli-tsc check`, pin mode with the bundled library) confirmed the pin diagnostics of most unrecorded groups (small repros in `triage/snip`); the CLI uses the bundled `lib`, not the prelude, so it did not reproduce F23 (`new Map().set(...)`), which depends on the prelude's `Map`.
- A fixture can be in several FALSE-ERR groups (16 are); group counts are fixtures, so they sum to more than 291.
- General deferral text exists: D-087 ("until the PRF rules, this compiler accepts programs the runtime's front end rejects, and INT-009 lists those as planned rows") and the INT-009 row ("each difference is a language row ... or an entry in docs/issues.md"). I do not count it as a record of any group: it names no behavior.

## Result

- FALSE-ERR 291: 249 fixtures fully recorded (23 of them harness artifacts); 42 have at least one UNRECORDED cause (20 groups).
- ACCEPTED-NEG 222: 171 recorded (11 are harness artifacts); 51 UNRECORDED (18 groups).
- GLOBALTYPE 1: recorded (I-030).
- Groups: FALSE-ERR 11 recorded or not a difference (F01-F11; F04 is the harness artifact) and 20 UNRECORDED (F12-F31); ACCEPTED-NEG 30 recorded or not a difference (N01-N30; N01 is the harness artifact) and 18 UNRECORDED (UN1-UN18). Total 41 + 38 groups (39 RECORDED, 2 harness artifacts, 38 UNRECORDED).

## Table 1: FALSE-ERR (we report, upstream accepts)

| # | Group (our message) | Count | Examples | Kind | Covering record |
|---|---|---|---|---|---|
| F01 | typed `catch (e: T)`, TS1196 "Catch clause variable type annotation must be 'any' or 'unknown'", and several catch clauses ("'try' expected") | 157 | `array_index_domain.ts`, `classes/range_error_builtin.ts`, `exceptions/multi_catch_first_match.ts` | FALSE-ERR | RECORDED `typed-multi-catch` (relax, PRF-009, Planned): "typed and multiple catch clauses, dispatched on the nominal class ... a parser extension"; plan PRF-009 names "typed multiple catch clauses (a parser extension)" |
| F02 | TS2488-style "Type 'Iterator<number>' must have a '[Symbol.iterator]()' method that returns an iterator" (for-of or spread over an `Iterator<T>` value or a user class with `iterator()`) | 50 | `array_keys_values_entries.subm`, `maps/iterate_for_of.subm`, `iterators/user_interface_iterable.subm` | FALSE-ERR | RECORDED `named-iterator-protocol` (relax, PRF-009): "an `Iterator<T>` value and a user class with `iterator()` wait for the hook"; I-032 "`[...map.values()]` (an `Iterator`) is rejected here ... row `named-iterator-protocol`" |
| F03 | untyped `catch (e)`: TS18046 "'e' is of type 'unknown'" | 21 | `array_sort_stable_merge.ts`, `classes/error_catch_closure_capture.ts`, `exceptions/catch_untyped_binds_error.ts` | FALSE-ERR | RECORDED `catch-binding-error` (model, PRF-009): "an untyped `catch (e)` binds `e: Error` (D8, O-19)" |
| F04 | "Cannot find module './util'" in multi-module package directories (and the TS2366 that follows an unresolved import) | 23 | `multi/sibling_import/lib.subm`, `multi/reexport_basic/lib.subm`, `classes/instanceof_cross_module/lib.ts` | FALSE-ERR | NOT A DIFFERENCE: harness checked a package's files one by one |
| F05 | `private` is module-scoped upstream: TS2341 on a private member used elsewhere in the module, TS2415 on a redeclared private field, TS2675 on extending a private constructor in the same module | 4 | `classes/static_mutable_private.ts`, `narrowing/class_private_field_same_module.ts`, `classes/field_redeclared_in_subclass.ts` (`classes/expect_error_private_constructor_cross_module/point.ts`, same cause) | FALSE-ERR | RECORDED §15 `class-private`: "`private` is class-scoped as in TypeScript (RT: module-scoped, D21) / stricter is safe"; Disagreements D21 |
| F06 | `Object.assign` merged members, typed `Object.values`/`entries` (TS2339, "unknown[] is not assignable", TS18046 on the value) | 4 | `object_assign_group_by.ts`, `object_enumeration/typed_values.ts`, `record_property_keys.ts` (`Object.assign(a, b).b1`) | FALSE-ERR | RECORDED I-043 (names `object_assign_group_by.ts` and `object_enumeration/typed_values.ts`); D-120; row `array-api` |
| F07 | `toString`/`toJson` on an unconstrained type parameter: TS2339 "Property 'toJson' does not exist on type 'T'" | 2 | `generics/tostring_on_t.subm`, `json/to_json_via_generic.subm` | FALSE-ERR | RECORDED I-046 (names both fixtures) |
| F08 | `import { Temporal } from "temporal"`, `import { JSON } from "json"`, `import * as Temporal from "temporal"`: TS2307 | 2 | `imports/import_prelude_namespace_forgiven.subm`, `imports/import_prelude_namespace_star_forgiven.subm` | FALSE-ERR | RECORDED `prelude-import-noop` (relax, INT-003): "importing a prelude namespace (`Temporal`) is accepted and does nothing" (the row does not name the module specifiers `temporal`, `json`, `@js-temporal/polyfill`) |
| F09 | `xs.flat(200)`: TS2345 "'200' is not assignable to 'FlatDepth | undefined'" | 1 | `array_flat_depth_budget.ts` | FALSE-ERR | RECORDED `array-api`: "`flat`'s depth is of an integer literal type, 0 to 20 here"; I-028 (the `FlatDepth` message) |
| F10 | `x == "a"` does not narrow `unknown` (TS2322) | 1 | `issue_regressions/literal_equality_aliases.ts` | FALSE-ERR | RECORDED `loose-eq-as-strict` (model, PRF-003): "other `==`/`!=` are checked and narrow exactly as `===`/`!==`" |
| F11 | TS2318 "Cannot find global type 'Promise'" at error elaboration (a negative fixture) | 1 | `expect_error_inferred_literal_weak_type.ts` | GLOBALTYPE | RECORDED I-030 (round 11 "Also": "when error elaboration looks for `Promise`", owner DIA-002 with PRF-001) |
| F12 | pin grammar errors on forms upstream's parser accepts: a function type in a union without parentheses (TS1385), a parenthesized return type of an arrow `(): (number) => 9` (TS1005 `'=>' expected`), enum members separated by a newline only (TS1357), a reserved word as an imported name `import { delete }` (TS1003), a raw newline inside a string literal (TS1002, TS1434), a trailing comma in a type-argument list `id<number,>(5)` (TS1009) | 7 | `arrow_return_type_forms.ts`, `narrowing/typeof_function_narrow.subm`, `asi_statement_ends_at_closing_brace.ts`, `http_dot_segments.ts`, `string_multiline_raw_newline.ts`, `trailing_commas.subm` | FALSE-ERR | UNRECORDED (only the multi-catch grammar is recorded; no row or issue names these) |
| F13 | `.toString()` / `.toJson()` on a value of type `unknown`: TS18046 | 3 | `unknown/tostring.subm`, `json/to_json_field_override.subm`, `temporal_to_json.subm` | FALSE-ERR | UNRECORDED (I-046 and `object-members` cover a type parameter, not `unknown`) |
| F14 | `"k" in u` with `u: unknown`: TS18046 | 2 | `property_regressions/in_erased_presence.ts`, `closure_sig_accessor_dispatch.ts` | FALSE-ERR | UNRECORDED |
| F15 | a class instance or an interface value used as `Record<string, V>`: assigned (TS2322) or cast (TS2352); with the TS2367 that follows on `record === value` | 6 | `records/record_accessors.ts`, `records/record_class_guards.ts`, `session_object_shapes.ts`, `embedding_models.ts`, `fs/data_object_shapes.ts`, `llm_record_view.ts` | FALSE-ERR | UNRECORDED |
| F16 | spread typing: a spread union or conditional (`{ ...(c ? named : {}) }`, `{ ...either }`) keeps a union (TS2339 on `copied.y`); spread of `Record`s keeps template-pattern signatures and a later index signature overrides an earlier property | 3 | `spread_of_conditional_or_union.ts`, `record_domain_spread.ts`, `records/record_features.ts` | FALSE-ERR | UNRECORDED |
| F17 | class member overrides: a subclass declaring one accessor half (TS2416, TS2540), narrowing or widening an overridden accessor or method, an optional or narrower redeclared field (TS2612 "will overwrite the base property", TS2416) | 3 | `classes/accessor_half_inherited.ts`, `override_slot_variance.ts`, `classes/field_redeclared_without_initializer.ts` | FALSE-ERR | UNRECORDED |
| F18 | the bare name of a generic class as a typed-catch type, `catch (e: MyErr)`: TS2314 "Generic type 'MyErr<T>' requires 1 type argument(s)" | 2 | `classes/catch_generic_error_bare.ts`, `generics/class_error_subclass.ts` | FALSE-ERR | UNRECORDED (a case of F01 the `typed-multi-catch` text does not state: erased type arguments) |
| F19 | `import type { v4 }` / `import { type v4 }` then `v4()`: TS1361 "cannot be used as a value because it was imported using 'import type'" | 2 | `contextual-keywords/type_only_import_statement.ts`, `contextual-keywords/type_only_import_inline.ts` | FALSE-ERR | UNRECORDED (`type-only-transitive` is about transitive packages) |
| F20 | `x instanceof Crate` where `type Crate = Shape` (alias of a class): TS2693 "only refers to a type" | 1 | `local_types/local_class_tests.ts` | FALSE-ERR | UNRECORDED |
| F21 | array literal taken apart by a pattern: the rest element is typed as a tuple (`tail.length === 3` is TS2367 "'2' and '3'") | 1 | `destructuring/array_literal_as_tuple.subm` | FALSE-ERR | UNRECORDED |
| F22 | parameter pattern with defaults and a default value: `[a, , c = 5] = [1]` (TS7031 "Binding element '(Missing)'"), `{ x, f = () => 2 } = { x: 1 }` (`() => 3` not assignable to `() => 2`) | 1 | `parameter_pattern_default_padding.ts` | FALSE-ERR | UNRECORDED |
| F23 | builder chain off `new Map()` with the expected type: `const m: Map<string, number> = new Map().set("y", 7)` infers `Map<unknown, unknown>` | 1 | `maps/postfix_chain_on_new.subm` | FALSE-ERR | UNRECORDED |
| F24 | callback parameter through an array spread: `const f: ((n: number) => number)[] = [...[(n) => n + 1]]` (TS7006) | 1 | `spread/array_iterable_parenthesized.ts` | FALSE-ERR | UNRECORDED |
| F25 | `zero && "and"` with `zero: {}` typed `string`, so `andZero === 0` is TS2367 | 1 | `empty_object/holds_primitives.ts` | FALSE-ERR | UNRECORDED |
| F26 | `[1, 2, 3] === [1, 2, 3]`: TS2839 "always return 'false' since JavaScript compares objects by reference" | 1 | `host_owned_vtables.ts` | FALSE-ERR | UNRECORDED (§12 `structural-equality` records the runtime semantics, not that the pin's check goes) |
| F27 | declared union narrowed by its initializer: `const c: Color = Color.Green; c !== Color.Red` (TS2367), `let m: string | number = 1; m += "a"` (TS2322) | 2 | `imports/export_modifier_ignored.subm`, `string_plus_number.ts` | FALSE-ERR | UNRECORDED (`plus-no-coercion` accepts `+` with a string; this is the pin's assignment narrowing) |
| F28 | narrowing the pin does not do: `typeof t[0] === "string"` on a union of tuples (TS2322), a field path through `outer!.inner` or `(outer as Outer).inner` (TS2531) | 2 | `narrowing/tuple_union_typeof_discriminator.subm`, `narrowing/non_null_receiver_preserves_path.ts` | FALSE-ERR | UNRECORDED |
| F29 | lone-surrogate halves joined by a template: `` `\ud83d${"\ude00"}` `` is not `"\u{1F600}"` (TS2322, TS2678, TS2366 on the switch) | 1 | `string_literal_lone_surrogates.ts` | FALSE-ERR | UNRECORDED (cause not fully known: see proposed N-7) |
| F30 | TS2869 "Right operand of ?? is unreachable" is an error here, a warning upstream (`likely_mistakes.rs`) | 1 | `redundant_nullish.ts` | FALSE-ERR | UNRECORDED |
| F31 | `type Tree = Record<string, Tree \| number>`: TS2456 circular alias | 1 | `records/record_recursive.ts` | FALSE-ERR | UNRECORDED |

## Table 2: ACCEPTED-NEG (upstream rejects, we accept)

Recorded groups (rule, row and quoted text):

| # | Group (upstream's rule) | Count | Examples | Covering record |
|---|---|---|---|---|
| N01 | `// expect-error-count: 0` (positive fixtures) | 11 | `check_discipline/clean_for_of/lib.ts`, `check_discipline/clean_unguarded/lib.ts` | NOT A DIFFERENCE (harness) |
| N02 | `check()` discipline: escape, placement, repeated read (`expect-warning`) | 30 | `check_discipline/escape_argument/lib.ts`, `check_discipline/placement_closure/lib.ts`, `check_discipline/repeated_read/lib.ts` | RECORDED §13 `security-check-discipline`: "Not in this compiler (operator, O-105): submilli-runtime runs it on our `TypedAst`" (the row names read-once only; escape and placement are the same pass, `rules/check_discipline/`) |
| N03 | `@capability` tags and payload keys | 8 | `package_rules/capability_extra_tag/lib.ts`, `doc_comments/expect_error_payload_key_missing_from_capability_doc.ts` | RECORDED §13 `capability-consistency` (O-104, not in this compiler) |
| N04 | doc comments of exported items | 2 | `package_rules/doc_consistency/lib.ts`, `package_rules/doc_callable_members/lib.ts` | RECORDED §13 `exported-docs`, `doc-consistency` (INT-008, Planned) |
| N05 | switch fallthrough ("no fallthrough") | 8 | `switch/errors/expect_error_switch_fallthrough.subm`, `issue_regressions/expect_error_switch_try_falls.ts`, `package_rules/switch_fallthrough/lib.ts` | RECORDED §13 `no-fallthrough` (INT-008) |
| N06 | unreachable code | 5 | `classes/expect_error_member_unreachable_code.ts`, `expect_error_exhaustive_switch_leaves_never.ts`, `package_rules/unreachable_code/lib.ts` | RECORDED §13 `unreachable-code`: "TS7027 is an error" (INT-008) |
| N07 | non-exhaustive `switch` over literals | 3 | `switch/errors/expect_error_switch_non_exhaustive_union.subm`, `narrowing/expect_error_switch_no_match_exit_narrows.ts`, `expect_error_switch_on_tag_spelled_union_lists_every_case.ts` | RECORDED §13 `exhaustive-switch`: "a `switch` over literals without `default` covers every value" (INT-008) |
| N08 | `super(...)` on every path; package declares no `main`; exported signature uses a private type | 6 | `expect_error_super_conditional.ts`, `multi/errors/main_decl/lib.subm`, `multi/errors/module_exported_type_private_type/util.subm` | RECORDED §13 `super-call`, `main-required`, `exported-signature-types` (INT-008) |
| N09 | loose nullish comparison (`x == null`, `null == undefined`, `x == void 0`) | 7 | `expect_error_loose_nullish_equality.ts`, `expect_error_loose_nullish_both_sides.ts`, `expect_error_loose_nullish_void.ts` | RECORDED §5 `eq-null`: "`x == null`, `x != undefined`" (PRF-003) |
| N10 | operand rules: `<` on booleans, unary `-` on string, `throw` of a non-`Error`, assigning a number to a catch binding, `++` on literal-typed storage | 5 | `expect_error_lt_on_boolean.subm`, `expect_error_unary_minus_string.ts`, `exceptions/expect_error_throw_non_error.subm`, `expect_error_arithmetic_write_to_literal_typed_field.ts` | RECORDED §5 `relational-same-type`, `unary-numeric`, `throw-error-only`, `update-write-soundness`; §11 `catch-binding-error` (PRF-003, PRF-009) |
| N11 | `any` | 2 | `types/expect_error_any_not_supported.ts`, `exceptions/expect_error_catch_any_binding.ts` | RECORDED §4 `any-ban` (PRF-002) |
| N12 | regex lookahead, lookbehind, backreference | 6 | `expect_error_regex_lookbehind.subm`, `expect_error_regex_named_backref.subm` | RECORDED §2 and §3 `regex-features` (PRF-009) |
| N13 | compiler limits that §14 names: syntax nesting 256, type size 65,536, type depth 512, class chain 62, typed tree height 1,024 | 7 | `expect_error_syntax_nesting_limit.ts`, `expect_error_type_size_limit.ts`, `expect_error_class_chain_limit.ts`, `expect_error_template_nesting_limit.ts` | RECORDED weakly: §14 "Runtime limits to match: syntax tree height 256, typed tree height 1,024, type nodes 65,536, type depth 512, class chain 62" (a statement with no owner issue or test; see UN18 for the limits it does not name) |
| N14 | upstream's own typing of stdlib calls: `Array.from` of array-likes (4, incl. `Keyed`), `concat` of arrays as elements, `JSON.stringify` of `undefined`, tuple mutators (`splice`, `push`, `sort`), `Object.assign` of different record domains | 10 | `expect_error_array_from_array_like_without_callback.ts`, `expect_error_tuple_push.subm`, `json/stringify_undefined_diagnostic.ts` | RECORDED I-029 (names 8 of these fixtures; `expect_error_array_from_keyed_array_like.subm`, `expect_error_tuple_push.subm`, `expect_error_tuple_sort.subm` are the same causes, not named) |
| N15 | host generics: `llm.call` without or with `unknown` or `T[]`, `session.get<unknown>` | 4 | `llm_call_unknown.ts`, `llm_call_open_type.ts`, `session_get_unknown.ts` | RECORDED §11 `host-generics` (PRF-009); I-029 |
| N16 | `JSON` used as a value | 3 | `json/expect_error_bare_json.subm`, `json/expect_error_let_json_parse.subm` | RECORDED §11 `product-intrinsics`, §3 `intrinsic-values` (PRF-009) |
| N17 | `as` to targets the runtime cannot test (host-backed `Response`, recursive interface) | 3 | `casts/expect_error_as_host_backed_interface.ts`, `json/parse_into_recursive_interface.subm`, `records/record_recursive_interface_error.ts` | RECORDED §8 `cast-targets` (PRF-006) |
| N18 | a method, an optional-chain method, a namespace member used as a value | 3 | `chain_generic_method_reference.ts`, `optional_chaining/expect_error_optional_method_reference.ts`, `imports/errors/namespace_member_as_value.subm` | RECORDED §11 `method-reference-value`, `namespace-function-value` (PRF-009); I-045 |
| N19 | `toString`/`toJson` member of another signature | 7 | `expect_error_tostring_wrong_signature.subm`, `expect_error_interface_to_string_property.ts`, `json/expect_error_to_json_wrong_type.subm` | RECORDED §5 `to-string-shape` (O-17: allowed, with a warning; PRF-008) |
| N20 | class rules: static field needs an initializer and cannot be optional; `this` outside a class body; class below the top level; class used as a value; static accessors | 6 | `classes/expect_error_static_field_no_init.ts`, `classes/issue_973_shorthand_boundary.ts`, `expect_error_class_in_function.ts`, `classes/expect_error_bare_class_value.ts`, `classes/expect_error_static_accessor.ts` | RECORDED §4 `static-field-init`; §2 `this-outside-class`, `class-forms` (static accessors are allowed, O-70, so the acceptance is decided), `construct-signatures` |
| N21 | getter-only or `readonly` member against a settable interface property | 3 | `classes/expect_error_getter_only_vs_settable.ts`, `readonly/getonly_cannot_implement_writable.ts` | RECORDED §6 `readonly-member-view` (PRF-004) |
| N22 | override declaring fewer parameters | 1 | `classes/expect_error_override_fewer_params.ts` | RECORDED §6 `rest-and-overrides`: "overrides declare every inherited parameter" |
| N23 | reading a setter-only accessor | 1 | `classes/expect_error_read_write_only.ts` | RECORDED I-036 (PRF-008) |
| N24 | narrowing invalidated by a closure or a getter, or through an element or union write | 8 | `binding_scope/captured_write.ts`, `narrowing/expect_error_module_let_written_by_function.ts`, `narrowing/expect_error_getter_path.ts`, `union_field_write_unnarrowable_receiver.ts` | RECORDED §7 `captured-reassignment`, `getter-narrowing`, `stable-predicate-reference`; §6 `union-member-write` (PRF-005, PRF-004) |
| N25 | user type-guard body does not narrow its parameter | 4 | `narrowing/expect_error_user_guard_body_unsound.subm`, `narrowing/issue_889_expect_error_arrow_guard.ts` | RECORDED §8 `user-predicates` (PRF-006) |
| N26 | forms the operator allows although upstream rejects: `for-in`, nested destructuring, `unknown` as a condition, `+` of a string and an object | 5 | `for_in_diagnostic.ts`, `destructuring/expect_error_nested.subm`, `unknown/expect_error_truthiness.subm`, `expect_error_string_plus_nullish_object.ts` | RECORDED §2 `for-in` (O-57), `nested-destructuring` (O-58); §5 `unknown-condition` (O-15), `plus-no-coercion` (O-12): acceptance is the decision |
| N27 | flag-gated forms: repeated call signatures, mixed enums, generic nested function, tuple rest, `export default` and default plus named imports | 6 | `errors/call_sig_duplicate.subm`, `enums/expect_error_enum_mixed_kinds.subm`, `expect_error_nested_function_generic.ts`, `expect_error_tuple_optional_rest_elements.ts`, `imports/errors/export_default.subm` | RECORDED §3 `overloads`, `enum-forms`, `generic-closures`, `tuple-rest`; §2 `default-exports` (PRF-001, PRF-008) |
| N28 | a namespace used as a value | 1 | `imports/errors/namespace_as_value.subm` | RECORDED I-041 (PRF-008) |
| N29 | relation hooks: nominal method interface, method parameter contravariance, `never` as a type argument, tuple index must be a literal | 5 | `interfaces/expect_error_method_interface_from_object.subm`, `generics/expect_error_method_parameter_contravariant.ts`, `expect_error_tuple_index_non_literal.subm` | RECORDED §6 `nominal-method-interfaces`, `method-parameter-variance`, `generic-limits` (PRF-004) |
| N30 | a `Record` read is `T | undefined` (upstream before SUB-2148) | 1 | `records/expect_error_record_read_origin.ts` | RECORDED §9 `record-read-undefined` (Dropped, D-098), `missing-value` (INT-010) |

Unrecorded groups:

| # | Group (upstream's rule) | Count | Examples | Covering record |
|---|---|---|---|---|
| UN1 | a class or accessor with only a setter against a readable property: `const b: Bag = new WriteOnly()`, `implements`, inherited | 5 | `classes/issue_987_setter_only.ts`, `property_regressions/expect_error_write_only_assignment.ts`, `property_regressions/expect_error_write_only_implements.ts` | UNRECORDED (I-036 covers the read only; upstream's text "member `note` is write-only (no getter)" is the same family) |
| UN2 | override compatibility: `void` override of a value method, an override requiring a parameter the base defaults | 2 | `expect_error_void_override_of_value_method.ts`, `classes/expect_error_override_requires_defaulted_parameter.ts` | UNRECORDED (`rest-and-overrides` names "declare every inherited parameter") |
| UN3 | assignment to a method: `Counter.reset = Counter.reset` | 1 | `classes/expect_error_assign_static_method.ts` | UNRECORDED |
| UN4 | `x instanceof C` of unrelated types is always false | 2 | `classes/expect_error_instanceof_unrelated.ts`, `generics/expect_error_class_instanceof_impossible.ts` | UNRECORDED |
| UN5 | a closure capturing a binding that a `for` head's destructuring declares | 2 | `destructuring/expect_error_for_initializer_capture.ts`, `loops/errors/expect_error_for_pattern_declarator_capture.ts` | UNRECORDED |
| UN6 | `new Uint8Array` without parentheses | 1 | `errors/new_no_parens.subm` | UNRECORDED |
| UN7 | closure returns: no-`return` block under a union return context is `void`; returns must have a covering type | 2 | `errors/no_return_closure_under_union_return.ts`, `expect_error_inferred_closure_returns_without_a_covering_type.ts` | UNRECORDED (`homogeneous-arrays` is about array literals) |
| UN8 | use before declaration: a nested function used before a local it captures, a later module variable used above its declaration, case-clause locals used from another clause | 10 | `expect_error_nested_function_used_before_capture.ts`, `expect_error_later_module_variable_inferred_type.ts`, `expect_error_switch_function_uses_other_clause_local.ts` | UNRECORDED (§15 `tdz` says "a captured read before initialization throws `ReferenceError`" and "all sources agree": upstream rejects at compile time) |
| UN9 | spread operands: an interface value, an array, two `Record`s of different key and value types | 3 | `spread/err_object_spread_interface.subm`, `spread/err_object_spread_non_object.subm`, `expect_error_record_compose_spread.ts` | UNRECORDED (I-029 names `expect_error_record_compose_assign.ts`, the `Object.assign` twin, not the spread) |
| UN10 | an enum used as a value: `const x = Direction` | 1 | `enums/expect_error_enum_as_value.subm` | UNRECORDED (`enum-forms` names mixed members and reverse mapping) |
| UN11 | `export { main }` in a script | 1 | `imports/errors/export_list.subm` | UNRECORDED (`script-export` names `export` on a declaration) |
| UN12 | calling a union of functions whose parameter types refer to themselves | 1 | `expect_error_union_of_functions_recursive_params.ts` | UNRECORDED |
| UN13 | generic class instance methods; a generic function bound to a value (`let f = id`) | 2 | `generics/expect_error_class_method_generic.ts`, `generics/expect_error_first_class_generic.subm` | UNRECORDED (`generic-function-expressions` names expressions, nested functions, call signatures) |
| UN14 | a block-local type using `typeof` of a local | 1 | `local_types/expect_error_local_type_typeof_local.ts` | UNRECORDED |
| UN15 | duplicate `case` label | 1 | `switch/errors/expect_error_switch_duplicate_case.subm` | UNRECORDED |
| UN16 | narrowing the pin does with less care: a `case` label that writes the discriminant or the chain root (3), equality between unrelated object types and `unknown` equal to `{}` or an interface (3), a field whose every member is ruled out (1), `finally` after `break` (1), `void` members and an effectful `void` guard (2), a guard on `leaves[key]` (1) | 11 | `narrowing/expect_error_case_label_update_rewrites_discriminant.ts`, `narrowing/expect_error_equality_keeps_overlapping_objects.ts`, `narrowing/expect_error_flow_finally_break.ts`, `undefined_narrowing/expect_error_void_member_is_not_narrowed_away.ts` | UNRECORDED (§7 lists six rules; none is these; §7's note "Dropped from T2: `object-equality-narrowing` (RT `===` is structural, so TypeScript's narrowing is sound there)" is contradicted by `expect_error_equality_keeps_overlapping_objects.ts`) |
| UN17 | a type predicate in a function type alias: `type Guard = (x: number) => x is number` | 1 | `narrowing/expect_error_user_guard_in_alias.subm` | UNRECORDED (`user-predicates` is about the body check) |
| UN18 | compile limits §14 does not name: type resolution nesting 256, runtime check 32,768 steps, 50,000 locals, 512 optional spreads | 4 | `expect_error_type_nesting_limit.ts`, `expect_error_runtime_check_limit.ts`, `expect_error_runtime_check_locals_limit.ts`, `expect_error_spread_fallback_limit.ts` | UNRECORDED (the last three are lowering limits, INT-005 to INT-006) |

## Contradictions with existing records found on the way

- §7 note on `object-equality-narrowing` (see UN16): the runtime's code at `ecfff0c7` keeps the object member on `x === y`; AGENTS "where the runtime's documents contradict its code, the code wins".
- §15 `tdz` "all sources agree" (see UN8): upstream also rejects a call of a nested function before a captured local is declared and a use of a later module variable above its declaration.
- `docs/runtime-contract.md` / the plan name rules of `typechecker/rules/` that §13 omits: `definite_assignment`, `missing_return`, `return_outside_function`, `finalizers`, `control_flow`. INT-008's text ("port upstream's rule passes") covers them, but no §13 row lists them; none appears in these 513 differences.

# Part 2. Proposed records

Ids in brackets (F12, UN4, ...) are the group numbers of `triage.md`. Fixture paths are under `crates/interpreter/tests/fixtures/` of submilli-public at `ecfff0c7`; `RT` is upstream's text. All rows are `Planned` and name an existing plan issue as owner. Where a group is the same cause as an existing record, the entry is an extension of that record (marked EXTEND). A `relax` or `model` row needs the operator-visible decision entry in `docs/decisions.md` that AGENTS.md asks for (not drafted here).

Owner choices: PRF-009 is the plan's catch-all for "runtime-semantic modeling" and already owns a parser extension (typed multi-catch); PRF-001 owns the syntax gate; PRF-002 declarations; PRF-003 operators and conditions; PRF-004 relation hooks; PRF-005 narrowing; PRF-007 records; PRF-008 classes, interfaces and modules; INT-003 imports; INT-005 and INT-006 type and full lowering. If PRF-009 passes the size rule with these, split an "acceptance parity" issue out of it (a recorded re-plan).

## A. Rows for `docs/divergences.md`

### Section 11 (prelude and standard library) or a new "Accepted forms" section

```
| upstream-grammar | forms the runtime's parser accepts that the pin's parser rejects: a function type in a union without parentheses (`number \| (v: number) => number`, TS1385), a parenthesized type as an arrow's return annotation (`(): (number) => 9`, TS1005 `'=>' expected`), enum members separated by a newline alone (`enum F { A⏎ B }`, TS1357), a reserved word as an imported name (`import { delete } from "submilli:http"`, TS1003), a raw newline inside a string literal (TS1002 and TS1434), a trailing comma in a type-argument list (`id<number,>(5)`, TS1009). Fixtures: `arrow_return_type_forms.ts`, `narrowing/typeof_aliased_union.subm`, `narrowing/typeof_function_narrow.subm`, `asi_statement_ends_at_closing_brace.ts`, `http_dot_segments.ts`, `string_multiline_raw_newline.ts`, `trailing_commas.subm` | relax | a parser extension of `submilli` mode with grammar tests, like `typed-multi-catch`; upstream accepts all of them, so no RT message | PRF-009 | Planned |
| in-unknown | `"k" in u` with `u: unknown` is accepted and evaluates at run time (`property_regressions/in_erased_presence.ts`, `closure_sig_accessor_dispatch.ts`); the pin reports TS18046 "'u' is of type 'unknown'" | relax | upstream accepts, so no RT message; the hook that gives `Object`'s members to `unknown` (I-046) also accepts `in` | PRF-009 | Planned |
| record-view | a class instance or an interface value is a `Record<string, V>`: `const r: Record<string, number> = new Counter()` and `x as Record<string, unknown>`; keys and values are checked when read or written, as the cast does (`records/record_accessors.ts`, `records/record_class_guards.ts`, `session_object_shapes.ts`, `embedding_models.ts`, `fs/data_object_shapes.ts`, `llm_record_view.ts`); the pin reports TS2322 and TS2352 (and TS2367 on `record === value`) | relax | upstream accepts, so no RT message; reading a field of the wrong type throws a catchable `TypeError` | PRF-007 | Planned |
| recursive-record-alias | `type Tree = Record<string, Tree \| number>` is accepted (`records/record_recursive.ts`); the pin reports TS2456 "Type alias 'Tree' circularly references itself" | relax | upstream accepts, so no RT message | PRF-007 | Planned |
| spread-typing | an object spread types as the runtime lays it out: a spread union or conditional merges its alternatives into one object type whose fields not in every alternative are optional (`{ ...(c ? named : {}) }`, `{ ...either }`); a spread `Record` keeps its index signature, a later signature overrides an earlier property (`{ total: 1, ...strings }` has `total: string`) and two template-pattern domains are both kept (`spread_of_conditional_or_union.ts`, `record_domain_spread.ts`, `records/record_features.ts`); the pin keeps a union, drops index signatures and reports TS2339 and TS2367 | model | upstream accepts, so no RT message | PRF-009 | Planned |
| spread-operands | `{ ...x }` is rejected for an interface-typed `x`, an array, and two `Record`s of different key and value types (`spread/err_object_spread_interface.subm`, `spread/err_object_spread_non_object.subm`, `expect_error_record_compose_spread.ts`); the pin accepts all three | strict | RT "only structural object types are accepted", "cannot spread", "different key and value types" | PRF-009 | Planned |
| override-inheritance | an accessor property's halves inherit independently, so a subclass may declare one half with another type than the inherited half; an override may narrow a return or widen a setter or parameter; a redeclared field may be narrower or optional with no initializer, and construction resets it (`classes/accessor_half_inherited.ts`, `override_slot_variance.ts`, `classes/field_redeclared_without_initializer.ts`); the pin reports TS2416, TS2540 and TS2612 | relax | upstream accepts, so no RT message | PRF-008 | Planned |
| override-compat | an override fills the inherited method's slot: a `void` override of a method that returns a value, and an override that requires a parameter the base gives a default, are errors (`expect_error_void_override_of_value_method.ts`, `classes/expect_error_override_requires_defaulted_parameter.ts`); the pin accepts both | strict | RT "override of method `m` is not compatible with the inherited signature", "a call through the inherited method may omit `y`" | PRF-008 | Planned |
| type-only-import | `import type { v }` and `import { type v }` are plain imports: the name is also a value (`contextual-keywords/type_only_import_statement.ts`: "`import type` is accepted as a synonym for a plain import"); the pin reports TS1361 on the value use | relax | upstream accepts, so no RT message | INT-003 | Planned |
| instanceof-alias | `x instanceof Crate` where `type Crate = Shape` names a class; a local interface does not hide the class of its name (`local_types/local_class_tests.ts`); the pin reports TS2693 | relax | upstream accepts, so no RT message | PRF-008 | Planned |
| instanceof-unrelated | `x instanceof C` where `x`'s type can never be an instance of `C`, including `Box<number>` against a subclass of `Box<string>`, is an error (`classes/expect_error_instanceof_unrelated.ts`, `generics/expect_error_class_instanceof_impossible.ts`); the pin accepts it for classes of equal shape | strict | RT "`{value_ty} instanceof {class_ty}` is always false: the types are not related" | PRF-008 | Planned |
| method-assignment | assigning to a method member, static or instance, is an error (`classes/expect_error_assign_static_method.ts`); the pin accepts it (the right-hand `Counter.reset` is also row `method-reference-value`) | strict | RT "cannot assign to static method `Counter.reset`", "cannot assign to method `{name}` on `{receiver_ty}`" | PRF-008 | Planned |
| for-init-capture | a closure capturing a binding declared by a `for` head's destructuring initializer is an error: the runtime declares such bindings before the loop (`destructuring/expect_error_for_initializer_capture.ts`, `loops/errors/expect_error_for_pattern_declarator_capture.ts`); the pin gives each iteration its copy | strict | RT "a closure captures `i`, which this `for` loop's destructuring initializer declares" | PRF-002 | Planned |
| new-no-parens | `new C` without an argument list is an error (`errors/new_no_parens.subm`); the pin accepts it | strict | RT "expected `(` after constructor name in `new` expression" | PRF-001 | Planned |
| closure-returns | a block-bodied closure with no `return` returns `void` under any union return context except `undefined` itself, so `const f: () => string \| undefined = () => {}` is an error; the returns of an unannotated closure need a type that covers them all (`errors/no_return_closure_under_union_return.ts`, `expect_error_inferred_closure_returns_without_a_covering_type.ts`); the pin accepts both and unions the returns | strict | RT "expected `() => string \| undefined`, got `() => void`", "return type `Loose` conflicts with earlier return `Narrow`" | PRF-004 | Planned |
| declaration-order | declaration order the pin does not check: a nested function used before a local it captures is declared; a module variable used by a function above its declaration needs a written type that names nothing declared below that function; a `case` clause's local used or written from another clause (10 fixtures: `expect_error_nested_function_*`, `expect_error_later_module_variable_*`, `expect_error_switch_function_uses_other_clause_local.ts`, `expect_error_switch_later_clause_writes_shadowed_name.ts`). Also corrects the `tdz` row of section 15, whose "all sources agree" and "a captured read before initialization throws `ReferenceError`" hold for variables, not for these | strict | RT "`add` is used before `base`, which it uses, is declared", "`items` is used by a function above its declaration, so its type must be written", "`tag` can't be used here: it uses `prefix`, which is declared in another `case` clause", "`count` is declared in another `case` clause" | PRF-002 | Planned |
| enum-as-value | an enum name used as a value (`const x = Direction`) is an error (`enums/expect_error_enum_as_value.subm`); the pin accepts it | strict | RT "`Direction` is an enum type, not a value" | PRF-008 | Planned |
| union-call-recursive | calling a union of functions whose parameter types refer to themselves is an error, where the pin merges the parameters (`expect_error_union_of_functions_recursive_params.ts`) | strict | RT "cannot call value of type" | PRF-004 | Planned |
| generic-methods | generic instance methods of a class, and a generic function bound to a value (`let f = id`) are rejected, as generic function expressions are (row `generic-function-expressions`; Cargo feature `generic-closures`): `generics/expect_error_class_method_generic.ts`, `generics/expect_error_first_class_generic.subm` | runtime-gap | RT "type parameters on class instance methods are not supported yet", "cannot bind generic function" | PRF-001 | Planned |
| local-type-typeof | a type declared in a block cannot use `typeof` of a local: the runtime lifts it to module scope (`local_types/expect_error_local_type_typeof_local.ts`); the pin accepts it | strict | RT "a type declared in a block can't use `typeof` on the local `x`" | PRF-008 | Planned |
| duplicate-case | a repeated `case` label is an error (`switch/errors/expect_error_switch_duplicate_case.subm`); the pin accepts it | strict | RT "duplicate `case` label" | PRF-003 | Planned |
| predicate-in-alias | a type predicate in a function type alias is a syntax error (`narrowing/expect_error_user_guard_in_alias.subm`: `type Guard = (x: number) => x is number`); the pin accepts it | strict | RT "expected" (a parse error) | PRF-001 | Planned |
| structural-equality-literals | `===` of two array or object values is accepted although the pin reports TS2839 "This condition will always return 'false' since JavaScript compares objects by reference, not value" (`host_owned_vtables.ts`: `[1, 2, 3] === [1, 2, 3]`); the runtime compares structurally (section 12 `structural-equality`) | relax | upstream accepts, so no RT message | PRF-003 | Planned |
| nullish-unreachable-severity | the pin's TS2869 "Right operand of ?? is unreachable because the left operand is never nullish" is a warning in `submilli` mode (`redundant_nullish.ts`: `("literal" ?? fail())`), as upstream's; the always-nullish case (TS2871) stays an error | relax | RT warning "right operand of `??` is unreachable because the left operand is never nullish", error "this expression is always nullish" | PRF-003 | Planned |
| narrowing-label-writes | a `case` label that writes the discriminant, or the root of the discriminant's access chain, invalidates what earlier clauses ruled out (`narrowing/expect_error_case_label_rewrites_chain_root.ts`, `expect_error_case_label_update_rewrites_discriminant.ts`, `expect_error_case_label_write_reaches_no_match_path.ts`); the pin keeps the narrowing | strict | RT "cannot read field `foo`", "expected `1`, got `number`", "expected `\"b\"`, got `\"a\"`" | PRF-005 | Planned |
| narrowing-equality-overlap | `x === y` keeps an object member of `x` although `y`'s object type is unrelated (one object can have both shapes), and an `unknown` equal to a `{}` or to an interface a primitive satisfies is not an `object` (`narrowing/expect_error_equality_keeps_overlapping_objects.ts`, `expect_error_unknown_equal_to_empty_object_stays_unknown.ts`, `expect_error_unknown_equal_to_primitive_holding_interface.ts`); the pin narrows to `null` and to `object`. Corrects the note under section 7 ("Dropped from T2: `object-equality-narrowing` ... TypeScript's narrowing is sound there"): upstream's code at `ecfff0c7` keeps the member, and the code wins (AGENTS.md decision policy 2) | strict | RT "expected `null`, got `P \| null`", "expected `object`, got `unknown`" | PRF-005 | Planned |
| narrowing-uncertain-reads | narrowing stops where a later write or alias could change the value: a field whose every member is ruled out is not `never` (`narrowing/expect_error_field_with_every_member_ruled_out_is_not_never.ts`), a `finally` that writes after a `break` (`narrowing/expect_error_flow_finally_break.ts`; the pin keeps `string` and accepts `x.length` where `x` is `null`), a `void` member survives `typeof v !== "undefined"` and `??` (`undefined_narrowing/expect_error_void_member_is_not_narrowed_away.ts`), a guard with an effect (`undefined_narrowing/expect_error_effectful_undefined_guard.ts`), a guard on `leaves[key]` whose key is narrowed (`narrowing/dropped_index_path_hint.ts`; an upstream limitation, so accepting it is sound) | strict | RT "expected `never`, got `E.B`", "cannot read field `length` on non-object type `null`", "cannot read field `x` on non-object type `void \| P`", "cannot preserve this guard" | PRF-005 | Planned |
```

### EXTEND existing rows

```
script-export   (section 10): add "an export list `export { main }` in a script is an error: RT "only valid in multi-file packages" (`imports/errors/export_list.subm`); the pin accepts it" (INT-003).
typed-multi-catch (section 11): add "the clause type may be the bare name of a generic class (`catch (e: MyErr)` for `class MyErr<T> extends Error`): type arguments are erased and the payload reads as `unknown` (`classes/catch_generic_error_bare.ts`, `generics/class_error_subclass.ts`); the pin reports TS2314" (PRF-009).
```

### Section 14 (Limits), after "Runtime limits to match: ..."

```
Also upstream's: type resolution nesting 256 levels (RT "type resolution nests deeper than the compiler limit of 256 levels"), 32,768 steps of one runtime check (RT "exceeds the compiler limit of 32768 steps"), 50,000 locals in a function (RT "needs more than the 50000 locals a function may have") and 512 optional spreads overriding one field (RT "overrides one field with more than 512 optional spreads"). The first is INT-005's (type lowering), the others INT-006's (full lowering); each ends in `CompilerFailure::Limit` or a lowering error, never a crash (fixtures `expect_error_type_nesting_limit.ts`, `expect_error_runtime_check_limit.ts`, `expect_error_runtime_check_locals_limit.ts`, `expect_error_spread_fallback_limit.ts`). The limits that §14 already names have no owner issue either; INT-005 and INT-006 should take them with these.
```

## B. Entries for `docs/issues.md` (numbered N-1 to N-8 here; the owner issue files them under the next free I- number)

EXTEND I-046 (unconstrained type parameter): append

```
- Also (the 513-fixture differential, 2026-11-08): a value of type `unknown` has `toString` and `toJson` upstream: `const n: unknown = 42; n.toString()`, `const u: unknown = o; u.toJson()` (`unknown/tostring.subm`, `json/to_json_field_override.subm`, `temporal_to_json.subm`); the pin reports TS18046 "'n' is of type 'unknown'". The same hook gives them to `unknown`.
```

EXTEND I-036 (setter-only accessor): append

```
- Also (the same differential): a class or accessor with only a setter is rejected where a readable property is needed, upstream: `const b: Bag = new WriteOnly()` ("expected `Bag`, got `WriteOnly`", with `note?: string` or `note: string` in `Bag`), `class C implements Bag { set note(v: string) {} }` and an inherited setter ("member `note` is write-only (no getter)"): `classes/issue_987_setter_only.ts`, `property_regressions/expect_error_write_only_assignment.ts`, `expect_error_optional_write_only.ts`, `expect_error_write_only_implements.ts`, `expect_error_inherited_write_only.ts`. The pin relates the setter's parameter type. Same owner: PRF-008's hook decides a setter-only property is not readable in a relation either.
```

EXTEND I-029: append "also `expect_error_array_from_keyed_array_like.subm` (`Array.from` of an array-like with a string index signature or index-named fields: RT "`Array.from` doesn't read the keyed entries of `Keyed`"), `expect_error_tuple_push.subm` and `expect_error_tuple_sort.subm` (the tuple mutators `push` and `sort`: RT "cannot call `push` on tuple")."

New entries:

```
## N-1 — A declared union is narrowed by its initializer, and comparisons and `+=` then fail

- Repro: through the API, `const c: Color = Color.Green; return c !== Color.Red;` and `let m: string | number = 1; m += "a";` (found by the fixture differential, 2026-11-08: `imports/export_modifier_ignored.subm`, `string_plus_number.ts`).
- Observed: TS2367 "This comparison appears to be unintentional because the types 'Color.Green' and 'Color.Red' have no overlap"; TS2322 "Type 'string' is not assignable to type 'number'" on the `+=` (checked at the narrowed type `number`) and TS2367 on the comparison that follows.
- Pin behavior: the same (assignment narrowing of a declared union; `let x: string | number = 1; x === "a"` gives TS2367 in the CLI).
- Upstream: accepts all of them; whether it narrows on an initializer at all is not known (its infer code reports a comparison only "when it can never be true", `infer/comparable.rs`).
- Owner: PRF-005 (narrowing): decide the rule (do not narrow a declared type by its initializer for a comparison, or compare against the declared type) as a `model` row.

## N-2 — `x && y` with `x: {}` takes the type of `y` alone

- Repro: `const zero: {} = 0; const andZero = zero && "and"; return andZero === 0;` (found by the differential: `empty_object/holds_primitives.ts`).
- Observed: `andZero` is `string`; TS2367 "the types 'string' and 'number' have no overlap" at `andZero === 0`.
- Pin behavior: the same (CLI).
- Upstream accepts: the runtime's `&&` returns the falsy primitive held in a `{}` (row `truthiness`); fixture asserts `andZero === 0`.
- Owner: PRF-003 (operators and conditions): type `x && y` for `x: {}` as `{} | typeof y`, a `model` row.

## N-3 — A rest element of an array pattern over an array literal is typed as a tuple

- Repro: `const [head, ...tail] = [1, "a", true]; tail.push("b"); tail.length === 3;` (found by the differential: `destructuring/array_literal_as_tuple.subm`).
- Observed: `tail` is the tuple `[string, boolean]`; TS2367 "the types '2' and '3' have no overlap" at the comparison.
- Pin behavior: the same (CLI).
- Upstream: the rest is an array of the remaining elements' types ("a rest element is an array", the fixture's comment), so it can grow and be indexed by any number.
- Owner: PRF-009 (a `model` row for the rest element of a pattern over a literal).

## N-4 — Parameter patterns with a default value pad their type differently

- Repro: `function skipped([a, , c = 5] = [1]): number { return a + c; }` and `function f({ x, f = () => 2 } = { x: 1 }): number { return x + f(); }` (found by the differential: `parameter_pattern_default_padding.ts`).
- Observed: TS7031 "Binding element '(Missing)' implicitly has an 'any' type" for the elided slot; TS2322 "Type '() => 3' is not assignable to type '() => 2'" for a defaulted function property.
- Pin behavior: the same (CLI).
- Upstream: accepts (the fixture's comment: "typed from its pattern, as in TypeScript: each defaulted slot or property the default lacks becomes optional"), with a padding default of any expression.
- Owner: PRF-009 (`model` row), or PRF-002 (declarations) if the padding is recorded with the required-annotation rules.

## N-5 — A builder chain off `new Map()` does not take its type arguments from the expected type

- Repro: `const m: Map<string, number> = new Map().set("y", 7);` (found by the differential: `maps/postfix_chain_on_new.subm`).
- Observed: `Map<unknown, unknown>` is not assignable to `Map<string, number>` (TS2322).
- Pin behavior: not the same in the command line: with the bundled `lib` `new Map()` is `Map<any, any>` and `const m: Map<string, number> = new Map().set("y", 7)` is accepted. With the prelude's `Map` (no `any`, so the unresolved arguments become `unknown`) the chain fails. The cause is the interplay of the pin's inference of `new Map()` with the prelude, found only through the API.
- Upstream: the constructor's `K` and `V` stay unresolved at the receiver and resolve from `.set`'s arguments and the assignment's expected type.
- Owner: PRF-009 (a `relax` row if kept: accepted, each type argument checked at the call).

## N-6 — An array spread does not give its elements the expected element type

- Repro: `const f: ((n: number) => number)[] = [...[(n) => n + 1]];` (found by the differential: `spread/array_iterable_parenthesized.ts`).
- Observed: TS7006 "Parameter 'n' implicitly has an 'any' type", also through parentheses `[...(([(n) => n + 1]))]`.
- Pin behavior: the same (CLI).
- Upstream: the array literal under a spread takes the context of the receiving array.
- Owner: PRF-009 (`relax`; fix by passing the context into the spread's operand).

## N-7 — Halves of a surrogate pair joined by a template are not the pair

- Repro: `type Face = "\u{1F600}" | "x"; const b: Face = `\ud83d${"\ude00"}`;` and `switch (k) { case `\ud83d${"\ude00"}`: ... }` (found by the differential: `string_literal_lone_surrogates.ts`; a single literal `"😀"` is accepted).
- Observed: TS2322 "Type '"😀"' is not assignable to type 'Face'", TS2678 "not comparable" on the case, and TS2366 on the switch that follows (not exhaustive).
- Pin behavior: not measured on Go. The literal's text prints as two lone surrogates, so the template's result is two 3-byte WTF-8 sequences, not one 4-byte character; read from the output, cause not confirmed in the code.
- Upstream: strings are UTF-16 code units (row `strings-utf16`), so the halves join into the pair (the fixture's comment: "a template joins them too").
- Owner: PRF-009 (a `model` row: literal types join halves as UTF-16), or INT-001's text projection if the cause is in the port's string representation (D-096).

## N-8 — Narrowing the pin does not do

- Repro: `function d(t: [string, string] | [number, number]): string { if (typeof t[0] === "string") { return t[1]; } return t[1].toString(); }` and `if (outer !== null && outer.inner !== null) { outer!.inner.value; (outer as Outer).inner.value; }` (found by the differential: `narrowing/tuple_union_typeof_discriminator.subm`, `narrowing/non_null_receiver_preserves_path.ts`).
- Observed: TS2322 "Type 'string | number' is not assignable to type 'string'"; TS2531 "Object is possibly 'null'" on the second path.
- Pin behavior: the same (CLI): `typeof t[0]` is no discriminant for a union of tuples, and a field path does not survive `!` or an `as` of its root.
- Upstream accepts both (a `typeof` of an element discriminates a tuple union; a redundant `!` or a checked cast preserves the field path).
- Owner: PRF-005 (`relax` rows, each with a decision).
```
