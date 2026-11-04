//! The scanner (Go package `scanner`): text to tokens, with regular expression
//! checks and comment ranges.
//!
//! PORT: Go scanner/utilities.go is ported in `crate::scanner_util` only.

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

pub mod comment_ranges;
pub(crate) mod keywords;
pub(crate) mod literals;
pub mod regexp;
pub(crate) mod runes;
// A scanner positioned on a source file. Not glob-exported.
pub mod source_file_scanner;
pub(crate) mod state;
pub(crate) mod tokens;
pub mod unicode_properties;

pub use comment_ranges::*;
pub use keywords::*;
pub use literals::*;
pub use regexp::*;
pub use runes::*;
pub use state::*;
pub use tokens::*;
pub use unicode_properties::*;
