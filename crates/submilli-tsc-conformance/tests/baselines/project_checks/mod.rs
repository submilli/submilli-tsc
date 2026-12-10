//! Port-only tests of checker, parser and loader behavior that ran through
//! `tsc -p` (the tsc runner and the `tsgo` bin) until DEL-004 deleted the
//! command line; each now checks its project through
//! `support::project_check`.
mod check_runs;
mod checker_split;
mod explain_files_cache;
mod extended_counts;
mod identity_matching_slots;
mod import_type_qualifier_depth;
mod instantiated_reference_members;
mod jsdoc_cut;
mod jsdoc_directives;
mod large_union_order;
mod never_intersection_order;
mod print_scope;
mod realpath_case;
mod spelling_memo;
mod stat_cache;
mod symbol_id_truncation;
mod untruncated_types;
