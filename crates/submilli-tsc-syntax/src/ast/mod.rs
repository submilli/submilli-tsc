//! The syntax tree (Go package `ast`): nodes, their store, factories, visitors
//! and syntax queries. It holds no semantic state beyond the fields the binder
//! writes.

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
pub mod clone;
pub mod factory;
pub(crate) mod factory_statements;
pub mod fields;
pub mod file_info;
pub(crate) mod ids;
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
pub mod misc;
pub mod node;
mod operators;
pub mod store;
pub mod synthetic;
pub mod update;
pub(crate) mod utilities;
pub mod visitor;

pub use clone::*;
pub use factory::*;
pub use factory_statements::*;
pub use fields::*;
pub use file_info::*;
pub use ids::*;
pub use misc::*;
pub use node::*;
pub use store::*;
pub use synthetic::*;
pub use update::*;
pub use utilities::*;
pub use visitor::*;
