//! The parser (Go `internal/parser`): text to nodes in the file's store.
//!
//! PORT: Go evaluates call arguments left to right. The Rust code parses
//! children into locals first, in the same order, and then calls the factory,
//! because `self.factory` cannot stay borrowed while a child parse runs.
//!
//! Go `func(p *Parser) T` arguments are passed as `&mut Self::method` or
//! `&mut |p: &mut Parser| ...`. That form works for both `impl FnMut`/`impl FnOnce`
//! generics and `&mut dyn FnMut` parameters.
//!
//! PORT: Go `*diagnostics.Message` parameters that can be nil are
//! `Option<&'static Message>`. Go `nodeSliceArena` allocations are plain
//! slices passed to `new_node_list` / `new_modifier_list`.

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

pub(crate) mod classes;
pub(crate) mod declarations;
pub(crate) mod expressions;
pub(crate) mod identifiers;
pub mod jsdoc;
pub(crate) mod lists;
pub(crate) mod lookahead;
pub(crate) mod modifiers;
pub(crate) mod modules;
pub(crate) mod pragmas;
pub mod references;
pub mod source_file;
pub(crate) mod state;
pub(crate) mod statements;
pub(crate) mod types;
pub mod utilities;

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod limits_tests;

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod grammar_tests;

pub use classes::*;
pub use declarations::*;
pub use expressions::*;
pub use identifiers::*;
pub use jsdoc::*;
pub use lists::*;
pub use lookahead::*;
pub use modifiers::*;
pub use modules::*;
pub use pragmas::*;
pub use references::*;
pub use source_file::*;
pub use state::*;
pub use statements::*;
pub use types::*;
pub use utilities::*;
