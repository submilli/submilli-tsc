//! The printer (Go package `printer`): nodes to text. It serves type display;
//! there is no JavaScript emit.

pub mod emit_context;
pub mod name_generator;
pub mod single_line_writer;
pub mod text_writer;
pub mod types;
// PORT: `factory` is not glob-exported. Its `NodeFactory` (Go
// `printer.NodeFactory`) would clash with `ast::NodeFactory` in the prelude.
pub mod change_tracker_writer;
pub mod factory;
pub mod helpers;
// PORT: not glob-exported. Its Go names are unexported, and the checker
// still has its own `get_trailing_semicolon_deferring_writer` until the
// checker lane ports its part of tsgo#3949.
pub mod semicolon_writer;
pub mod utilities;

pub use change_tracker_writer::*;
pub use emit_context::*;
pub use helpers::*;
pub use name_generator::*;
pub use single_line_writer::*;
pub use text_writer::*;
pub use types::*;
pub use utilities::*;

pub(crate) mod comments;
pub(crate) mod declarations;
pub(crate) mod expressions;
pub(crate) mod lists;
pub(crate) mod name_generation;
pub(crate) mod signatures;
pub(crate) mod source_files;
pub(crate) mod state;
pub(crate) mod statements;
pub(crate) mod tokens;
pub(crate) mod type_nodes;
pub(crate) mod writing;

pub use comments::*;
pub use declarations::*;
pub use expressions::*;
pub use lists::*;
pub use name_generation::*;
pub use signatures::*;
pub use source_files::*;
pub use state::*;
pub use statements::*;
pub use tokens::*;
pub use type_nodes::*;
pub use writing::*;
