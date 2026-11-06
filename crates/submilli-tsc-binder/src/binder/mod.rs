//! The binder (Go `internal/binder`): makes symbols and the flow graph of one file
//! and writes binder fields of its nodes. It computes no type.
//!
//! PORT: Go stores binder output on AST nodes and on `ast.SourceFile`. Here
//! the binder writes the symbol, the added flags and the flow node of a
//! node into its node record (`ast/store.rs`) while it runs, as Go writes
//! the node, and keeps the other node fields, `file_bind` and `flow_nodes`
//! in `Binder` (`NodeBindRecords`). `BoundFile::install` moves those into
//! the `OnceCell`s of the file at the end.
//! Binder code must read and write node binder data through the `Binder`
//! helpers (`node_symbol`, `set_node_symbol`, `node_flags`,
//! `get_locals`, `flow`, `flow_mut`, ...), not through `Node::symbol()` and
//! friends: before the install a record can hold the ids of the file's own
//! arena, and the other fields are not in the file yet.

pub(crate) mod declarations;
pub(crate) mod flow_graph;
pub(crate) mod state;
pub(crate) mod strict_mode;
pub(crate) mod symbols;
pub(crate) mod tree_walk;
pub(crate) mod work;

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

pub use declarations::*;
pub use flow_graph::*;
pub use state::*;
pub use strict_mode::*;
pub use symbols::*;
pub use tree_walk::*;
