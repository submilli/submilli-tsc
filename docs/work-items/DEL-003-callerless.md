# DEL-003 — callerless items left in retained code

Items of retained modules whose only remaining occurrence is their
definition and that DEL-003's deleted files used (token scan over every
tracked `*.rs` file, 2026-10-29: a name defined in the candidate that
occurs nowhere else in it, and more often at `afb6fac0`). They stay (D-033,
D-036); ARC-007 deletes the unused ones when its crate split makes them
`pub(crate)`:

- `diag.rs`: 131 generated message statics (declaration emit, source map
  and transform messages). The catalog is generated from the pin's
  `diagnosticMessages.json` and stays whole (D-013).
- `printer/factory.rs`, `printer/emit_context.rs`, `printer/helpers.rs`,
  `printer/types.rs`: Go `printer` package helpers that only the
  transforms called (emit helper constructors, the transform variable
  environment, emit helper statics). The printer stays whole (D-004)
  except the source map writer (D-036).
- `ast/*`, `astdata/ast_generated.rs`, `scanner_util.rs`, `frontend/tspath`,
  `modulespecifiers/tspath_extension.rs`, `checker/types.rs`: Go `ast`,
  `scanner` and `tspath` helpers.
- `checker/nodebuilder.rs`: the NodeBuilder entry points that only the
  declaration emit called (Go `nodebuilder.go`); `checker_p15.rs`
  `get_referenced_value_or_alias_symbol`.
- `program.rs` `is_source_file_not_json` and `get_source_files_to_emit`
  (the token scan misses the second: `program_lookup.rs` has functions of
  the same name), `ls_program.rs`
  `get_type_checker_for_file` and `execute/incremental/program.rs`
  `begin_nested_emit` (Go `compiler` and `incremental` functions; DEL-004
  deletes `execute`).
- `execute/build/orchestrator.rs` `build_references`, `execute/tsc/compile.rs`
  `error_writer` (DEL-004 deletes `execute`), and Go `testutil` helpers of
  the harness (`support/test_sys.rs`, `support/mock_watch_backend.rs`).

```text
crates/ts_goport/src/ast/fields.rs:1189 fn is_try_statement (occurrences: 1 now, 5 at the base)
crates/ts_goport/src/ast/fields.rs:1399 fn is_named_imports (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/ast/fields.rs:1575 fn is_no_substitution_template_literal (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/ast/fields.rs:1596 fn is_postfix_unary_expression (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/ast/fields.rs:2121 fn is_syntax_list (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/ast/fields.rs:2415 fn is_synthetic_reference_expression (occurrences: 1 now, 5 at the base)
crates/ts_goport/src/ast/node.rs:1292 fn with_pos (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/ast/utilities_p1.rs:1226 fn is_modifier_like (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/ast/utilities_p1.rs:1357 fn is_array_binding_or_assignment_element (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/ast/utilities_p1.rs:1985 fn is_method_or_accessor (occurrences: 1 now, 5 at the base)
crates/ts_goport/src/ast/utilities_p1.rs:2300 const OEK_ALL_EXCEPT_ASSERTIONS_OR_EXPRESSIONS_WITH_TYPE_ARGUMENTS (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/ast/utilities_p1.rs:2303 const OEK_EXPRESSION_TYPE_PASSTHROUGH (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/ast/utilities_p2.rs:1289 fn is_external_module_indicator (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/ast/utilities_p2.rs:1297 fn is_export_namespace_as_default_declaration (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/ast/utilities_p3.rs:1323 fn is_default_import (occurrences: 1 now, 5 at the base)
crates/ts_goport/src/ast/utilities_p5.rs:524 fn get_rest_indicator_of_binding_or_assignment_element (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/ast/utilities_p5.rs:662 fn is_non_contextual_keyword (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/ast/visitor.rs:307 fn visit_slice (occurrences: 1 now, 25 at the base)
crates/ts_goport/src/astdata/ast_generated.rs:4018 type ExportSpecifierNode (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/astdata/ast_generated.rs:4191 type DestructuringAssignment (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/checker_p15.rs:1659 fn get_referenced_value_or_alias_symbol (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:207 fn node_builder_index_info_to_index_signature_declaration (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:225 fn node_builder_serialize_return_type_for_signature (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:245 fn node_builder_serialize_type_parameters_for_signature (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:274 fn node_builder_serialize_type_for_declaration (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:294 fn node_builder_serialize_type_for_expression (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:427 fn node_builder_symbol_to_expression (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/nodebuilder.rs:557 fn node_builder_try_js_type_node_to_type_node (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/checker/types.rs:1440 fn is_intersection (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/execute/build/orchestrator.rs:571 fn build_references (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/execute/incremental/program.rs:203 fn begin_nested_emit (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/execute/tsc/compile.rs:100 fn error_writer (occurrences: 3 now, 5 at the base)
crates/ts_goport/src/execute/tsc/compile.rs:325 fn error_writer (occurrences: 3 now, 5 at the base)
crates/ts_goport/src/frontend/tspath/extension.rs:212 fn has_json_file_extension (occurrences: 2 now, 4 at the base)
crates/ts_goport/src/frontend/tspath/path.rs:1408 fn try_rooted_path_from_absolute (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/modulespecifiers/tspath_extension.rs:204 fn has_json_file_extension (occurrences: 2 now, 4 at the base)
crates/ts_goport/src/printer/emit_context.rs:1007 fn set_assigned_name (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/emit_context.rs:1022 fn set_class_this (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/emit_context.rs:1038 fn read_emit_helpers (occurrences: 1 now, 13 at the base)
crates/ts_goport/src/printer/emit_context.rs:1043 fn add_emit_helper (occurrences: 1 now, 19 at the base)
crates/ts_goport/src/printer/emit_context.rs:1109 fn set_external_helpers_module_name (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/emit_context.rs:1141 fn is_call_to_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/emit_context.rs:1429 fn set_synthetic_leading_comments (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/emit_context.rs:1470 fn set_synthetic_trailing_comments (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/emit_context.rs:1513 fn set_type_node (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/emit_context.rs:230 fn end_and_merge_variable_environment (occurrences: 1 now, 7 at the base)
crates/ts_goport/src/printer/emit_context.rs:246 fn add_variable_declaration (occurrences: 1 now, 52 at the base)
crates/ts_goport/src/printer/emit_context.rs:352 fn add_lexical_declaration (occurrences: 1 now, 6 at the base)
crates/ts_goport/src/printer/emit_context.rs:382 fn merge_environment (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/emit_context.rs:582 fn get_auto_generate_info (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/emit_context.rs:644 fn unset_original (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/emit_context.rs:943 fn assign_source_map_range (occurrences: 1 now, 6 at the base)
crates/ts_goport/src/printer/emit_context.rs:964 fn token_source_map_range (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1012 fn new_add_disposable_resource_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1038 fn new_dispose_resources_helper (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1059 const FIELD (occurrences: 1 now, 8 at the base)
crates/ts_goport/src/printer/factory.rs:1062 const UNTRANSFORMED (occurrences: 1 now, 8 at the base)
crates/ts_goport/src/printer/factory.rs:1067 fn new_class_private_field_get_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1100 fn new_class_private_field_set_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1136 fn new_class_private_field_in_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1150 fn new_object_define_property_call (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1172 fn new_reflect_get_call (occurrences: 1 now, 9 at the base)
crates/ts_goport/src/printer/factory.rs:1189 fn new_reflect_set_call (occurrences: 1 now, 7 at the base)
crates/ts_goport/src/printer/factory.rs:1212 fn new_function_bind_call (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1226 fn new_immediately_invoked_arrow_function (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1247 fn new_export_default (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1253 fn new_external_module_export (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1269 fn new_assign_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1292 fn new_rest_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1351 fn new_await_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1364 fn new_async_generator_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1392 fn new_async_delegator_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1407 fn new_async_values_helper (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1423 fn new_awaiter_helper (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1484 fn new_es_decorate_class_context_object (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1714 fn new_es_decorate_class_element_context_object (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1803 fn new_es_decorate_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1830 fn new_run_initializers_helper (occurrences: 1 now, 7 at the base)
crates/ts_goport/src/printer/factory.rs:1855 fn new_template_object_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1868 fn new_prop_key_helper (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1880 fn new_set_function_name_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1901 fn new_import_default_helper (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:1915 fn new_import_star_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1928 fn new_export_star_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:1944 fn new_assignment_target_wrapper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:1981 fn new_rewrite_relative_import_extensions_helper (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:329 fn new_this_expression (occurrences: 1 now, 28 at the base)
crates/ts_goport/src/printer/factory.rs:370 fn new_logical_or_expression (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:381 fn new_logical_and_expression (occurrences: 1 now, 5 at the base)
crates/ts_goport/src/printer/factory.rs:408 fn new_strict_inequality_expression (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:453 fn inline_expressions (occurrences: 1 now, 22 at the base)
crates/ts_goport/src/printer/factory.rs:511 fn create_for_of_binding_statement (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:588 fn new_global_method_call (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:602 fn new_function_call_call (occurrences: 1 now, 8 at the base)
crates/ts_goport/src/printer/factory.rs:617 fn new_array_slice_call (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:713 fn ensure_use_strict (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:734 fn split_standard_prologue (occurrences: 1 now, 8 at the base)
crates/ts_goport/src/printer/factory.rs:748 fn split_custom_prologue (occurrences: 1 now, 4 at the base)
crates/ts_goport/src/printer/factory.rs:818 fn get_local_name (occurrences: 1 now, 10 at the base)
crates/ts_goport/src/printer/factory.rs:835 fn get_export_name (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/factory.rs:897 fn get_external_module_or_namespace_export_name (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:941 fn new_decorate_helper (occurrences: 1 now, 3 at the base)
crates/ts_goport/src/printer/factory.rs:972 fn new_metadata_helper (occurrences: 1 now, 5 at the base)
crates/ts_goport/src/printer/factory.rs:988 fn new_param_helper (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/printer/helpers.rs:315 static ASYNC_SUPER_HELPER (occurrences: 1 now, 6 at the base)
crates/ts_goport/src/printer/helpers.rs:331 static ADVANCED_ASYNC_SUPER_HELPER (occurrences: 1 now, 6 at the base)
crates/ts_goport/src/printer/types.rs:117 fn has_allow_name_substitution (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/program.rs:4446 fn is_source_file_not_json (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/program/ls_program.rs:1410 fn get_type_checker_for_file (occurrences: 1 now, 2 at the base)
crates/ts_goport/src/scanner_util.rs:1808 fn get_text_of_js_doc_comment (occurrences: 1 now, 2 at the base)
crates/ts_goport/tests/go_baselines/support/mock_watch_backend.rs:212 fn send_overflow (occurrences: 1 now, 2 at the base)
crates/ts_goport/tests/go_baselines/support/test_sys.rs:449 fn get_file_map_with_build (occurrences: 1 now, 3 at the base)
crates/ts_goport/tests/go_baselines/support/test_sys.rs:913 fn rename_file_no_error (occurrences: 1 now, 4 at the base)
crates/ts_goport/tests/go_baselines/support/test_sys.rs:926 fn replace_file_text_all (occurrences: 1 now, 5 at the base)
crates/ts_goport/tests/go_baselines/support/test_sys.rs:939 fn prepend_file (occurrences: 1 now, 5 at the base)
crates/ts_goport/tests/go_baselines/support/test_sys.rs:951 fn error_writer (occurrences: 3 now, 5 at the base)
crates/ts_goport/tests/go_baselines/support/test_sys.rs:98 fn tsc_default_lib_content (occurrences: 1 now, 14 at the base)
crates/ts_goport/tests/multi_program.rs:497 fn watch_frees_file_versions (occurrences: 1 now, 3 at the base)
```
