//! The file system and path layer of the Go frontend: paths (`tspath`), file
//! systems (`vfs`), JSON, the names of TypeScript's lib files (`bundled`;
//! the files are test data) and small Go `core` helpers.
//! The syntax and program crates extend this module with the parser, the
//! scanner and the loader.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

pub mod bundled;
pub mod json;
pub mod json_ext;
pub mod json_indexmap;
pub mod nativepath;
pub mod osutil;
pub mod prelude;
pub mod semver;
pub mod string_edit;
pub mod stringutil_compare;
pub mod syscall;
pub mod tspath;
pub mod vfs;
