//! Go packages `vfs`, `vfs/osvfs`, `vfs/cachedvfs`, `vfs/wrapvfs`, `vfs/vfsmatch`.
//!
//! The file system interface (`Fs`) and its implementations. A program reads files
//! only through its host, which holds one.
pub mod cachedvfs;
pub mod mod_impl;
pub mod osvfs;
pub mod vfsmatch;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod vfsmatch_tests;
pub mod wrapvfs;
pub use cachedvfs::*;
pub use mod_impl::*;
pub use osvfs::*;
pub use vfsmatch::*;
pub use wrapvfs::*;
