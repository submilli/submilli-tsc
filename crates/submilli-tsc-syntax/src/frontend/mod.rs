//! The scanner and the parser of the Go frontend, with the factory and
//! text-change helpers they share. It re-exports the core crate's
//! `frontend` (paths, file systems, JSON, the bundled libs), so
//! `crate::frontend::` names both; the program crate adds the loader and
//! module resolution.

pub use submilli_tsc_core::frontend::*;
pub(crate) mod ast_factory;
pub mod core_ext;
pub mod core_textchange;
pub mod parser;
pub mod prelude;
pub mod scanner;
pub use ast_factory::*;
