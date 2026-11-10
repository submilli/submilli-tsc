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
//! The runtime's API (INT-001, `docs/runtime-contract.md` §1.2): `compile`
//! and `typechecker::infer` hold upstream's front-end entry points at
//! upstream's paths, over the contract's types (the crate
//! `submilli_tsc_contract`), and `SyntaxTree` is this compiler's syntax tree
//! where upstream has its `Ast` (CD-001). Behind them: `front_end` (the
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

mod bindings;
pub mod boundary;
pub mod command_line;
pub mod compile;
mod compile_thread;
mod front_end;
pub mod frontend;
mod global_scope;
mod lowering;
mod memory_fs;
mod modules;
pub mod prelude;
mod sources;
mod syntax_tree;
pub mod typechecker;
mod unavailable;

pub use compile::{ParsedScript, ScriptImports, parse_script, typecheck_to_typed_ast};
pub use syntax_tree::SyntaxTree;
pub use typechecker::{infer, infer_package};

pub use submilli_tsc_binder::binder;
pub use submilli_tsc_checker::{checker, evaluator, flags, program, pseudochecker};
pub use submilli_tsc_core::go_assert;
pub use submilli_tsc_core::{astdata, debug, diag, diagnostics, gostd, hashing, jsnum, options};
pub use submilli_tsc_program::modulespecifiers;
pub use submilli_tsc_syntax::{args, ast, core, printer, scanner_util};
