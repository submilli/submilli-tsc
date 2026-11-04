//! Go package `tspath`.
//!
//! Path text operations. It touches no file system.
pub mod dynamic;
pub mod extension;
pub mod path;
pub use dynamic::*;
pub use extension::*;
pub use path::*;
