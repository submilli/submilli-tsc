//! The scanner (Go package `scanner`): text to tokens, with regular expression
//! checks and comment ranges.
//!
//! PORT: Go scanner/utilities.go is ported in `crate::scanner_util` only.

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
