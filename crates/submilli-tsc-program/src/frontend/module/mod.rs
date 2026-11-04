//! Go package `module`.
//!
//! The module resolver: specifiers to files, read through a `ResolutionHost`.

pub mod cache;
pub mod entrypoints;
pub(crate) mod loading;
pub(crate) mod patterns;
pub(crate) mod resolver;
pub mod staticresolver;
pub mod types;
pub mod util;

pub use cache::*;
pub use entrypoints::*;
pub use loading::*;
pub use patterns::*;
pub use resolver::*;
pub use staticresolver::*;
pub use types::*;
pub use util::*;
