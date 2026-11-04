//! Helpers of Go `checker/utilities.go`: no type computation of their own beyond
//! ordering and small reads.

pub(crate) mod collections;
pub(crate) mod sorting;
pub(crate) mod syntax;

pub use collections::*;
pub use sorting::*;
pub use syntax::*;
