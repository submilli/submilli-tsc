//! The program loader of the Go frontend (`compiler`), module resolution
//! (`module`) and `package.json` reads (`packagejson`). It re-exports the
//! syntax crate's `frontend` (with the core crate's), so
//! `crate::frontend::` names all of them.

pub use submilli_tsc_syntax::frontend::*;
pub mod compiler;
pub mod module;
pub mod packagejson;
pub mod prelude;
