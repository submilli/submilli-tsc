//! Go frontend port: scanner, parser, tspath, vfs, module resolution and the
//! program loader.
//!
//! The modules that come from `submilli_tsc_util` below are declared in
//! `src/util_root.rs`.

pub use submilli_tsc_util::frontend::bundled;
pub mod compiler;
pub mod core_ext;
pub mod diagnosticwriter;
pub use submilli_tsc_util::frontend::json;
pub mod module;
pub use submilli_tsc_util::frontend::{nativepath, osutil, syscall};
pub mod packagejson;
pub mod parser;
pub mod prelude;
pub mod scanner;
pub use submilli_tsc_util::frontend::semver;
pub use submilli_tsc_util::frontend::tspath;
pub use submilli_tsc_util::frontend::vfs;
// Language-service support files. Not glob-exported in the frontend prelude.
pub use submilli_tsc_util::frontend::core_bfs;
pub use submilli_tsc_util::frontend::core_binarysearch;
pub use submilli_tsc_util::frontend::core_nodemodules;
pub mod core_textchange;
pub use submilli_tsc_util::frontend::json_ext;
pub use submilli_tsc_util::frontend::stringutil_compare;
pub(crate) mod ast_factory;
pub use ast_factory::*;
