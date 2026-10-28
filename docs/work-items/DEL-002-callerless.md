# DEL-002 — callerless public items left in retained code

`pub` items of retained modules whose only remaining occurrence is their
definition and that a file DEL-002 deleted used (token scan over every
tracked `*.rs` file, 2026-10-28). They stay (D-033):

- `checker/exports.rs`, `checker/services.rs`: the host query API that
  DEL-001 kept (INT-001 decides what the facade exposes).
- `checker_p18.rs` `get_type_of_symbol_at_location` (Go
  `GetTypeOfSymbolAtLocation`), `types.rs` `SubstitutionType::subst_constraint`
  (Go `SubstConstraint`), `parsing_helpers.rs` `parse_string_array_strict`
  (Go `parseStringArrayStrict`): Go package helpers; ARC-007 deletes the
  unused ones when its crate split makes them `pub(crate)`.

No item outside the Effect module existed only for the Effect rules.

```text
crates/ts_goport/src/checker/checker_p18.rs:1083 get_type_of_symbol_at_location (deleted refs 25)
crates/ts_goport/src/checker/exports.rs:18 get_string_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:23 get_number_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:28 get_boolean_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:33 get_void_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:38 get_undefined_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:43 get_null_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:48 get_any_type (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:58 get_never_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:63 get_unknown_type (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:68 get_big_int_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:73 get_es_symbol_type (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:78 get_non_primitive_type (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:108 get_union_type_exported (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:131 get_global_symbol_exported (deleted refs 4)
crates/ts_goport/src/checker/exports.rs:166 get_immediate_aliased_symbol_exported (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:200 get_type_from_type_node_exported (deleted refs 3)
crates/ts_goport/src/checker/exports.rs:215 get_property_of_type_exported (deleted refs 19)
crates/ts_goport/src/checker/exports.rs:267 get_signatures_of_type_exported (deleted refs 39)
crates/ts_goport/src/checker/exports.rs:276 get_declared_type_of_symbol_exported (deleted refs 21)
crates/ts_goport/src/checker/exports.rs:281 get_type_of_symbol_exported (deleted refs 15)
crates/ts_goport/src/checker/exports.rs:291 get_constraint_of_type_parameter_exported (deleted refs 4)
crates/ts_goport/src/checker/exports.rs:296 get_true_type_of_conditional_type (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:301 get_false_type_of_conditional_type (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:306 get_default_from_type_parameter_exported (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:320 get_base_constraint_of_type_exported (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:325 get_type_predicate_of_signature_exported (deleted refs 3)
crates/ts_goport/src/checker/exports.rs:355 get_return_type_of_signature_exported (deleted refs 33)
crates/ts_goport/src/checker/exports.rs:365 get_local_type_parameters_of_class_or_interface_or_type_alias_exported (deleted refs 6)
crates/ts_goport/src/checker/exports.rs:396 get_resolved_signature_exported (deleted refs 15)
crates/ts_goport/src/checker/exports.rs:402 get_type_of_property_of_type_exported (deleted refs 6)
crates/ts_goport/src/checker/exports.rs:407 get_contextual_type_for_argument_at_index_exported (deleted refs 2)
crates/ts_goport/src/checker/exports.rs:447 resolve_name_exported (deleted refs 10)
crates/ts_goport/src/checker/exports.rs:463 get_base_types_exported (deleted refs 1)
crates/ts_goport/src/checker/exports.rs:505 get_type_arguments_exported (deleted refs 3)
crates/ts_goport/src/checker/exports.rs:520 get_index_infos_of_type_exported (deleted refs 3)
crates/ts_goport/src/checker/exports.rs:556 is_type_assignable_to_exported (deleted refs 7)
crates/ts_goport/src/checker/exports.rs:561 get_union_type_ex_exported (deleted refs 1)
crates/ts_goport/src/checker/services.rs:21 get_symbols_in_scope_exported (deleted refs 1)
crates/ts_goport/src/checker/services.rs:181 get_exports_of_module_exported (deleted refs 3)
crates/ts_goport/src/checker/services.rs:377 get_number_index_type (deleted refs 2)
crates/ts_goport/src/checker/services.rs:388 get_call_signatures (deleted refs 1)
crates/ts_goport/src/checker/services.rs:438 try_get_member_in_module_exports_and_properties (deleted refs 42)
crates/ts_goport/src/checker/services.rs:490 get_contextual_type_exported (deleted refs 3)
crates/ts_goport/src/checker/services.rs:744 get_shorthand_assignment_value_symbol (deleted refs 4)
crates/ts_goport/src/checker/services.rs:1440 get_signature_from_declaration_exported (deleted refs 1)
crates/ts_goport/src/checker/types.rs:2580 subst_constraint (deleted refs 2)
crates/ts_goport/src/frontend/tsoptions/parsing_helpers.rs:123 parse_string_array_strict (deleted refs 7)
```
