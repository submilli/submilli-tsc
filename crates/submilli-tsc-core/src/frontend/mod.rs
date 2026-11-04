//! The file system and path layer of the Go frontend: paths (`tspath`), file
//! systems (`vfs`), JSON, the bundled lib files and small Go `core` helpers.
//! The syntax and program crates extend this module with the parser, the
//! scanner and the loader.

pub mod bundled;
pub mod core_bfs;
pub mod core_binarysearch;
pub mod core_nodemodules;
pub mod json;
pub mod json_ext;
pub mod json_indexmap;
pub mod nativepath;
pub mod osutil;
pub mod prelude;
pub mod semver;
pub mod stringutil_compare;
pub mod syscall;
pub mod tspath;
pub mod vfs;
