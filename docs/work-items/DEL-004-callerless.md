# DEL-004 — callerless items left in retained code

Items of retained modules whose only remaining occurrence is their
definition and that DEL-004's deleted code used (token scan over every
`*.rs` file of `crates/ts_goport`, 2026-10-29: a name defined in the
candidate that occurs nowhere else in it, and more often at `785fea00`;
test code left out). They stay (D-033, D-038); ARC-007 deletes the unused
ones when its crate split makes them `pub(crate)`:

- `diag.rs`: 67 generated message statics of the command line (help,
  `--init`, build mode statuses, watch summaries, `Version_0`, ...). The
  catalog is generated from the pin's `diagnosticMessages.json` and stays
  whole (D-013).
- `frontend/diagnosticwriter.rs`: Go `diagnosticwriter` functions that only
  the watch and build reporters called (`format_diagnostics_status_*`,
  `try_clear_screen`); the module moved whole (D-038).
- `frontend/tsoptions`: Go `tsoptions` helpers of the command line and the
  build info (`BUILD_OPTIONS_DID_YOU_MEAN_DIAGNOSTICS`,
  `set_compiler_options`, `possibly_matches_directory_name`,
  `compiler_options_affect_*`); DEL-011 owns `tsoptions`.
- `program.rs`, `program/ls_program.rs`, `frontend/compiler/program_lookup.rs`:
  Go `compiler` functions that only the incremental program or the build
  orchestrator called (`get_semantic_diagnostics_for_incremental` and its
  `start_semantic_diagnostics_for_incremental` in both files — the token
  scan misses them because both files define the name —,
  `send_checker_barrier`, `is_missing_path`,
  `get_resolved_type_reference_directives`) and port-only helpers of the
  bins and `tsc -b` (`release_program_in_background_later`,
  `glibc_tunables`); DEL-006 (threads) and ARC-002 own them.
- `ast/file_version.rs` `diagnostic_file_versions`, `ast/misc.rs`
  `set_external_data`, `checker/checker_p17.rs` `get_ambient_modules`,
  `core.rs` `FxIndexSet`, `frontend/bundled.rs` `EMBEDDED`,
  `frontend/vfs/osvfs.rs` `os_args`, `options.rs` `empty_compiler_options`:
  Go `ast`, `checker`, `core`, `bundled`, `vfs` helpers and port-only
  helpers whose callers were in `execute` or the bins.

The scan compares names, so an item that shares its name with a used one
is not listed. The round 1 review's function scan found these too, and
they stay for the same owners:

- Without a caller: `program.rs` `carry_symbol_ids_of`,
  `carry_symbol_ids_of_every_pool`, `wait_for_background_releases`,
  `release_program_in_background`, `send_type_checker_job_for_file`
  (DEL-006, ARC-002); `frontend/vfs/osvfs.rs` `getwd_error_text`;
  `ast/misc.rs` `new_diagnostic_from_serialized` (the build info's);
  `frontend/compiler/files_parser.rs` `FileRefs::of_kept_parse`;
  `frontend/parser/utilities.rs` `parse_with_options`;
  `diagnostics_loc.rs` `preload_localized_messages` (DEL-007);
  `gostd/rlimit.rs` `raise_open_file_limit`, `gostd/context.rs`
  `register_waker` and `unregister_waker`, `gostd/slices.rs`
  `stable_sort_by_hot` (ARC-008, DEL-006); `ast/file_version.rs`
  `set_watch_process` (ARC-003); `checker/utilities_p2.rs` `skip_alias`.
- Called by tests only: `frontend/compiler/files_parser.rs`
  `start_default_lib_prefetch`; `jemalloc_layout.rs` `jemalloc_layout` and
  `thp_guard.rs` `thp_guard` and `long_running` (DEL-005);
  `program.rs` `explain_files_relative_to`; the `early_bind = false` arm of
  `program/go_frontend.rs` `install_new_program` (every caller passes
  `true` since the tsc-only loaders went).

```text
crates/ts_goport/src/ast/file_version.rs:361	diagnostic_file_versions	(base uses 3)
crates/ts_goport/src/ast/misc.rs:349	set_external_data	(base uses 1)
crates/ts_goport/src/checker/checker_p17.rs:1246	get_ambient_modules	(base uses 1)
crates/ts_goport/src/core.rs:14	FxIndexSet	(base uses 28)
crates/ts_goport/src/diag.rs:1415	Could_not_write_file_0_Colon_1	(base uses 2)
crates/ts_goport/src/diag.rs:1416	Option_project_cannot_be_mixed_with_source_files_on_a_command_line	(base uses 1)
crates/ts_goport/src/diag.rs:1422	A_tsconfig_json_file_is_already_defined_at_Colon_0	(base uses 1)
crates/ts_goport/src/diag.rs:1428	The_specified_path_does_not_exist_Colon_0	(base uses 1)
crates/ts_goport/src/diag.rs:1456	Cannot_find_a_tsconfig_json_file_at_the_current_directory_Colon_0	(base uses 2)
crates/ts_goport/src/diag.rs:1495	X_tsconfig_json_is_present_but_will_not_be_loaded_if_files_are_specified_on_commandline_Use_ignoreConfig_to_skip_this_error	(base uses 1)
crates/ts_goport/src/diag.rs:1526	Version_0	(base uses 6)
crates/ts_goport/src/diag.rs:1696	Found_1_error_Watching_for_file_changes	(base uses 4)
crates/ts_goport/src/diag.rs:1697	Found_0_errors_Watching_for_file_changes	(base uses 4)
crates/ts_goport/src/diag.rs:1707	Project_references_may_not_form_a_circular_graph_Cycle_detected_Colon_0	(base uses 1)
crates/ts_goport/src/diag.rs:1802	File_Layout	(base uses 1)
crates/ts_goport/src/diag.rs:1803	Environment_Settings	(base uses 1)
crates/ts_goport/src/diag.rs:1804	See_also_https_Colon_Slash_Slashaka_ms_Slashtsconfig_Slashmodule	(base uses 1)
crates/ts_goport/src/diag.rs:1806	For_nodejs_Colon	(base uses 1)
crates/ts_goport/src/diag.rs:1807	X_and_npm_install_D_types_Slashnode	(base uses 1)
crates/ts_goport/src/diag.rs:1808	Other_Outputs	(base uses 1)
crates/ts_goport/src/diag.rs:1809	Stricter_Typechecking_Options	(base uses 1)
crates/ts_goport/src/diag.rs:1810	Style_Options	(base uses 1)
crates/ts_goport/src/diag.rs:1811	Recommended_Options	(base uses 1)
crates/ts_goport/src/diag.rs:1818	Project_0_is_out_of_date_because_output_1_is_older_than_input_2	(base uses 1)
crates/ts_goport/src/diag.rs:1820	Project_0_is_up_to_date_because_newest_input_1_is_older_than_output_2	(base uses 1)
crates/ts_goport/src/diag.rs:1822	Project_0_is_out_of_date_because_output_file_1_does_not_exist	(base uses 1)
crates/ts_goport/src/diag.rs:1823	Failed_to_delete_file_0	(base uses 2)
crates/ts_goport/src/diag.rs:1824	Project_0_is_up_to_date_with_d_ts_files_from_its_dependencies	(base uses 1)
crates/ts_goport/src/diag.rs:1825	Projects_in_this_build_Colon_0	(base uses 1)
crates/ts_goport/src/diag.rs:1826	A_non_dry_build_would_delete_the_following_files_Colon_0	(base uses 1)
crates/ts_goport/src/diag.rs:1827	A_non_dry_build_would_build_project_0	(base uses 1)
crates/ts_goport/src/diag.rs:1828	Building_project_0	(base uses 1)
crates/ts_goport/src/diag.rs:1829	Updating_output_timestamps_of_project_0	(base uses 1)
crates/ts_goport/src/diag.rs:1830	Project_0_is_up_to_date	(base uses 1)
crates/ts_goport/src/diag.rs:1831	Skipping_build_of_project_0_because_its_dependency_1_has_errors	(base uses 1)
crates/ts_goport/src/diag.rs:1833	Project_0_can_t_be_built_because_its_dependency_1_has_errors	(base uses 1)
crates/ts_goport/src/diag.rs:1839	Options_0_and_1_cannot_be_combined	(base uses 5)
crates/ts_goport/src/diag.rs:1840	Updating_unchanged_output_timestamps_of_project_0	(base uses 1)
crates/ts_goport/src/diag.rs:1841	A_non_dry_build_would_update_timestamps_for_output_of_project_0	(base uses 1)
crates/ts_goport/src/diag.rs:1846	Project_0_is_out_of_date_because_output_for_it_was_generated_with_version_1_that_differs_with_current_version_2	(base uses 1)
crates/ts_goport/src/diag.rs:1847	Skipping_build_of_project_0_because_its_dependency_1_was_not_built	(base uses 1)
crates/ts_goport/src/diag.rs:1849	Project_0_can_t_be_built_because_its_dependency_1_was_not_built	(base uses 1)
crates/ts_goport/src/diag.rs:1855	Project_0_is_being_forcibly_rebuilt	(base uses 1)
crates/ts_goport/src/diag.rs:1867	Project_0_is_out_of_date_because_buildinfo_file_1_indicates_that_some_of_the_changes_were_not_emitted	(base uses 1)
crates/ts_goport/src/diag.rs:1868	Project_0_is_up_to_date_but_needs_to_update_timestamps_of_output_files_that_are_older_than_input_files	(base uses 1)
crates/ts_goport/src/diag.rs:1869	Project_0_is_out_of_date_because_config_file_does_not_exist	(base uses 1)
crates/ts_goport/src/diag.rs:1874	Project_0_is_out_of_date_because_buildinfo_file_1_indicates_there_is_change_in_compilerOptions	(base uses 1)
crates/ts_goport/src/diag.rs:1882	Project_0_is_out_of_date_because_buildinfo_file_1_indicates_that_file_2_was_root_file_of_compilation_but_not_any_more	(base uses 1)
crates/ts_goport/src/diag.rs:1891	Project_0_is_out_of_date_because_buildinfo_file_1_indicates_that_program_needs_to_report_errors	(base uses 1)
crates/ts_goport/src/diag.rs:1892	Project_0_is_out_of_date_because_input_1_does_not_exist	(base uses 1)
crates/ts_goport/src/diag.rs:1894	Project_0_is_out_of_date_because_it_has_errors	(base uses 1)
crates/ts_goport/src/diag.rs:2089	X_one_of_Colon	(base uses 1)
crates/ts_goport/src/diag.rs:2090	X_one_or_more_Colon	(base uses 1)
crates/ts_goport/src/diag.rs:2091	X_type_Colon	(base uses 1)
crates/ts_goport/src/diag.rs:2092	X_default_Colon	(base uses 2)
crates/ts_goport/src/diag.rs:2101	You_can_learn_about_all_of_the_compiler_options_at_0	(base uses 2)
crates/ts_goport/src/diag.rs:2103	Using_build_b_will_make_tsc_behave_more_like_a_build_orchestrator_than_a_compiler_This_is_used_to_trigger_building_composite_projects_which_you_can_learn_more_about_at_0	(base uses 2)
crates/ts_goport/src/diag.rs:2104	COMMON_COMMANDS	(base uses 1)
crates/ts_goport/src/diag.rs:2105	ALL_COMPILER_OPTIONS	(base uses 1)
crates/ts_goport/src/diag.rs:2107	BUILD_OPTIONS	(base uses 2)
crates/ts_goport/src/diag.rs:2108	COMMON_COMPILER_OPTIONS	(base uses 1)
crates/ts_goport/src/diag.rs:2109	COMMAND_LINE_FLAGS	(base uses 1)
crates/ts_goport/src/diag.rs:2110	X_tsc_Colon_The_TypeScript_Compiler	(base uses 4)
crates/ts_goport/src/diag.rs:2111	Compiles_the_current_project_tsconfig_json_in_the_working_directory	(base uses 1)
crates/ts_goport/src/diag.rs:2113	Ignoring_tsconfig_json_compiles_the_specified_files_with_default_compiler_options	(base uses 1)
crates/ts_goport/src/diag.rs:2115	Build_a_composite_project_in_the_working_directory	(base uses 1)
crates/ts_goport/src/diag.rs:2116	Creates_a_tsconfig_json_with_the_recommended_settings_in_the_working_directory	(base uses 1)
crates/ts_goport/src/diag.rs:2118	Compiles_the_TypeScript_project_located_at_the_specified_path	(base uses 1)
crates/ts_goport/src/diag.rs:2119	An_expanded_version_of_this_information_showing_all_possible_compiler_options	(base uses 1)
crates/ts_goport/src/diag.rs:2121	Compiles_the_current_project_with_additional_settings	(base uses 1)
crates/ts_goport/src/diag.rs:2658	Visit_https_Colon_Slash_Slashaka_ms_Slashtsconfig_to_read_more_about_this_file	(base uses 1)
crates/ts_goport/src/frontend/bundled.rs:70	EMBEDDED	(base uses 1)
crates/ts_goport/src/frontend/compiler/program_lookup.rs:127	is_missing_path	(base uses 1)
crates/ts_goport/src/frontend/compiler/program_lookup.rs:268	get_resolved_type_reference_directives	(base uses 1)
crates/ts_goport/src/frontend/diagnosticwriter.rs:830	format_diagnostics_status_with_color_and_time	(base uses 2)
crates/ts_goport/src/frontend/diagnosticwriter.rs:843	format_diagnostics_status_and_time	(base uses 2)
crates/ts_goport/src/frontend/diagnosticwriter.rs:854	try_clear_screen	(base uses 1)
crates/ts_goport/src/frontend/tsoptions/decls.rs:1715	compiler_options_affect_semantic_diagnostics	(base uses 1)
crates/ts_goport/src/frontend/tsoptions/decls.rs:1726	compiler_options_affect_declaration_path	(base uses 1)
crates/ts_goport/src/frontend/tsoptions/decls.rs:1737	compiler_options_affect_emit	(base uses 1)
crates/ts_goport/src/frontend/tsoptions/errors.rs:246	BUILD_OPTIONS_DID_YOU_MEAN_DIAGNOSTICS	(base uses 3)
crates/ts_goport/src/frontend/tsoptions/parsed_command_line.rs:830	set_compiler_options	(base uses 4)
crates/ts_goport/src/frontend/tsoptions/parsed_command_line.rs:991	possibly_matches_directory_name	(base uses 1)
crates/ts_goport/src/frontend/vfs/osvfs.rs:75	os_args	(base uses 4)
crates/ts_goport/src/options.rs:292	empty_compiler_options	(base uses 1)
crates/ts_goport/src/program.rs:1689	glibc_tunables	(base uses 4)
crates/ts_goport/src/program.rs:2794	release_program_in_background_later	(base uses 2)
crates/ts_goport/src/program.rs:3680	send_checker_barrier	(base uses 4)
```
