//! `submilli_tsc`: the facade of the compiler. It holds the command line
//! (`src/bin/submilli-tsc.rs`, whose check is `command_line`'s) and its
//! diagnostic writer (`frontend::diagnosticwriter`), and re-exports the
//! modules of the crates below at the paths they had before the crate
//! split, so the command line
//! and the conformance harness name the whole compiler at `submilli_tsc::`.
//! `prelude` and `frontend::prelude` are the preludes of the whole compiler.
//! `boundary` is the per-program boundary that the command line checks
//! through.
//!
//! The API (INT-001, INT-018, `docs/runtime-contract.md` §1): `compile`
//! holds [`TscFrontEnd`], this compiler as the engine's `FrontEnd` (the
//! trait and the contract's types are upstream's crate
//! `submilli_front_end`, D-224), and `typechecker::infer` with
//! `SyntaxTree` the phase entry points below it. Behind them: `front_end` (the
//! program of the caller's sources, the check, the diagnostic projection),
//! `global_scope` (the global scope rendered from the runtime's
//! `PackageDeclaration`s, INT-002), `unavailable` (the names only the
//! checker may use), `modules` (Submilli's module resolution and the
//! import checks, INT-003), `bindings` (the rules of what an import binds
//! and a script declares, INT-013), `lowering` (to the contract's `TypedAst`),
//! `memory_fs` (the sources in memory, D-006) and `compile_thread` (the
//! compile thread and the one panic backstop).
//!
//! The crates, from the bottom: `submilli_tsc_core`, `submilli_tsc_syntax`,
//! `submilli_tsc_binder`, `submilli_tsc_program`, `submilli_tsc_checker`
//! (`docs/architecture.md`, "Crates").

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unused_mut,
    clippy::pedantic,
    clippy::all,
    non_snake_case
)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

mod absent_member_rules;
mod any_rules;
mod array_rules;
mod asserted;
#[cfg(test)]
mod asserted_path_hook_tests;
#[cfg(test)]
mod asserted_write_hook_tests;
mod bindings;
pub mod boundary;
mod call_like;
mod cast_rules;
#[cfg(test)]
mod cast_values_stack_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod causes;
mod class_declaration_rules;
mod class_rules;
pub mod command_line;
pub mod compile;
mod compile_thread;
mod computed_key_rules;
#[cfg(test)]
mod condition_value_hook_tests;
mod conversion_rules;
mod copy_rules;
mod declaration_rules;
mod delete_rules;
pub mod diagnostic;
mod directive_rules;
mod early_error_rules;
mod element_keys;
#[cfg(test)]
mod empty_arrays_stack_tests;
mod enum_values;
mod exception_rules;
mod feature_rules;
pub mod features;
#[cfg(test)]
mod filled_array_hook_tests;
mod filled_length;
mod flow_walks;
mod front_end;
pub mod frontend;
mod function_rules;
mod function_type_rules;
mod gate;
mod generic_conversions;
mod generic_rules;
mod getter_reads;
mod global_scope;
mod hints;
#[cfg(test)]
mod joint_types_stack_tests;
#[cfg(test)]
mod left_way_hook_tests;
#[cfg(test)]
mod loop_call_hook_tests;
#[cfg(test)]
mod loop_condition_hook_tests;
mod lowering;
mod member_rules;
mod memory_fs;
mod module_rules;
mod modules;
mod name_place;
mod namespace_rules;
#[cfg(test)]
mod narrowed_row_hook_tests;
#[cfg(test)]
mod narrowing_hook_tests;
mod narrowing_rules;
#[cfg(test)]
mod only_read_stack_tests;
mod operator_rules;
#[cfg(test)]
mod optional_value_hook_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod oracle;
#[cfg(test)]
mod overlap_hook_tests;
mod override_rules;
mod package_config;
#[cfg(test)]
mod path_narrowing_hook_tests;
mod pattern_reads;
mod pattern_rules;
mod predicate_rules;
pub mod prelude;
#[cfg(test)]
mod profile_hook_tests;
mod prototype_rules;
mod quoting;
#[cfg(all(test, unix))]
mod scaling_tests;
mod sources;
mod span_sets;
mod spread_rules;
mod syntax_tree;
#[cfg(test)]
mod texts_of_keys_stack_tests;
mod this_construct;
#[cfg(test)]
mod time_limits;
mod type_parts;
#[cfg(test)]
mod type_row_hook_tests;
pub mod typechecker;
mod typescripts_errors;
mod unavailable;
#[cfg(test)]
mod work_hook_tests;

#[cfg(any(test, feature = "test-support"))]
pub use compile::FeaturedFrontEnd;
pub use compile::TscFrontEnd;
pub use features::{Feature, Features};
pub use syntax_tree::SyntaxTree;
pub use typechecker::{infer, infer_package};

pub use submilli_tsc_binder::binder;
pub use submilli_tsc_checker::{checker, evaluator, flags, program, pseudochecker};
pub use submilli_tsc_core::go_assert;
pub use submilli_tsc_core::{
    astdata, budget, debug, diag, diagnostics, gostd, hashing, jsnum, options,
};
pub use submilli_tsc_program::modulespecifiers;
pub use submilli_tsc_syntax::{args, ast, core, printer, scanner_util};
