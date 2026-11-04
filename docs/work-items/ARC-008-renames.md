# ARC-008 — renames

Every `go_*` function and macro outside the panic emulation, `GoUnit`, the
`gostring` module and the items named for its marker, with the name by role
that ARC-008 gave each (D-065). The rename is by token (`<old>`) over
`crates/` and `tools/`, so locals and fields with the same name followed. Kept
Go names: the panic emulation (`go_panic`, `go_panic_typed`, `go_repanic`,
`go_after_recover`, `go_recover`, `in_go_recover`, `resume_go_panic`,
`print_go_panic`, `go_nil_dereference`, `go_nil_dereference_at`, `go_assert!`,
`go_panic_text`, `go_node_as_panic`, `go_signal_line`, `go_panic_lines`, and
their tests), which SAF-002 removes; locals and fields that hold a Go value
(`go_type`, `go_pos`, `go_plain`, ...).

| Old | New |
|---|---|
| `GoUnit` | `TextUnit` |
| `GO_STRING_MARKER_BYTES` | `UNIT_MARKER_BYTES` |
| `GO_STRING_MARKER` | `UNIT_MARKER` |
| `go_string_marker_at` | `unit_marker_at` |
| `find_go_string_marker` | `find_unit_marker` |
| `contains_go_string_marker` | `contains_unit_marker` |
| `go_unit_at` | `unit_at` |
| `go_unit_before` | `unit_before` |
| `go_unit_bytes` | `unit_bytes` |
| `go_unit_cut_at` | `unit_cut_at` |
| `go_string_bytes` | `text_bytes` |
| `go_to_valid_utf8` | `bytes_to_valid_utf8` |
| `go_string_from_bytes` | `port_form_from_bytes` |
| `go_string_from_utf8` | `port_form_from_utf8` |
| `push_go_string_from_utf8` | `push_port_form_from_utf8` |
| `go_value_from_bytes` | `value_form_from_bytes` |
| `go_value_owned` | `value_form_owned` |
| `go_value` | `value_form` |
| `go_len` | `byte_len` |
| `compare_go_bytes_slices` | `compare_text_bytes_slices` |
| `compare_go_bytes` | `compare_text_bytes` |
| `compare_go_strings` | `compare_by_bytes` |
| `go_has_prefix` | `has_byte_prefix` |
| `go_has_suffix` | `has_byte_suffix` |
| `go_slice` | `byte_slice` |
| `go_cut_slice` | `cut_slice` |
| `go_runes` | `runes_of_bytes` |
| `go_map_runes` | `map_runes_of_bytes` |
| `go_decode_rune_bytes` | `utf8_decode_rune_bytes` |
| `go_decode_js_string_rune_bytes` | `decode_js_string_rune_in_bytes` |
| `decode_go_js_string_rune` | `decode_js_string_rune_with_byte_len` |
| `go_byte_offset` | `text_byte_offset` |
| `push_go_bytes` | `push_bytes` |
| `go_utf16_len` | `utf16_len_of_bytes` |
| `go_byte_slice_grow` | `byte_append_capacity` |
| `go_ptr_slice_grow_ladder` | `pointer_append_capacity_ladder` |
| `go_ptr_slice_grow` | `pointer_append_capacity` |
| `gostring` | `byte_text` |
| `go_flags` | `flag_set` |
| `go_enum` | `int_enum` |
| `go_symbol_name` | `symbol_name_with_class_id` |
| `go_private_name` | `private_name_with_class_id` |
| `go_node_text_len` | `node_text_byte_len` |
| `go_control_flow_container` | `unmemoized_control_flow_container` |
| `go_bytes_of` | `text_bytes_of` |
| `go_string_bytes_list` | `text_bytes_list` |
| `go_property_of_type` | `property_of_object_type` |
| `go_struct_name` | `pin_struct_name` |
| `go_bytes_prefix_keeps_go_string_order` | `bytes_prefix_keeps_byte_order` |
| `go_bytes_prefix` | `bytes_prefix` |
| `go_kind_of_type_name` | `reflect_kind_of_type_name` |
| `go_type_name` | `reflect_type_name` |
| `go_type_string` | `reflect_type_string` |
| `go_consume_value` | `consume_value_unbuffered` |
| `go_decode_rune_len` | `decode_rune_len` |
| `go_full_rune` | `full_rune` |
| `go_quote_rune_bytes` | `quote_rune_bytes` |
| `go_get_directory_path` | `reference_get_directory_path` |
| `go_rune_count_in_string` | `rune_count_in_string` |
| `go_string_from_os` | `value_form_from_os` |
| `go_star_index` | `byte_star_index` |
| `go_parse_int` | `parse_int_ignoring_error` |
| `go_unit_rune` | `unit_rune` |
| `go_equal_fold` | `reference_equal_fold` |
| `go_get_spelling_suggestion` | `reference_spelling_suggestion` |
| `go_levenshtein_with_max` | `reference_levenshtein_with_max` |
| `go_byte_helpers_follow_go_bytes` | `byte_helpers_follow_text_bytes` |
| `go_string_marker_found_in_long_and_short_text` | `unit_marker_found_in_long_and_short_text` |
| `go_string_port_form_is_injective` | `port_form_is_injective` |
| `go_pad` | `pad_runes` |
| `go_repeat_with_a_negative_count_is_a_go_panic` | `repeat_text_with_a_negative_count_is_a_go_panic` |
| `go_repeat` | `repeat_text` |
| `go_math_pow_matches_go_test_pow` | `pin_math_pow_matches_go_test_pow` |
| `go_math` | `pin_math` |
| `go_atoi` | `atoi` |
| `go_rune_count` | `count_runes` |
| `go_repo` | `pin_dir` |
| `go_path_base` | `slash_path_base` |
| `go_path_clean` | `slash_path_clean` |
| `go_path_dir` | `slash_path_dir` |
| `go_path_join` | `slash_path_join` |
| `go_sprintf_verbs` | `sprintf_verbs` |
| `go_sprintf` | `sprintf` |
| `go_quote` | `quote_path` |
| `go_file_name` | `absolute_file_name` |
| `go_bytes` (test) | `wtf8_bytes` |
| `random_go_bytes` (test) | `random_byte_string` |
| `comment_go_len_at_least` | `comment_byte_len_at_least` |
| `text_has_no_go_string_marker` | `text_has_no_unit_marker` |
| `set_text_has_no_go_string_marker` | `set_text_has_no_unit_marker` |
| `save_text_has_no_go_string_marker` (local) | `save_text_has_no_unit_marker` |
| `skip_go_string_marker_scans` | `skip_unit_marker_scans` |
| `GO_STRING_MARKER_LEAD` | `UNIT_MARKER_LEAD` |
| `text_bytes` (method) | `pattern_bytes` |
