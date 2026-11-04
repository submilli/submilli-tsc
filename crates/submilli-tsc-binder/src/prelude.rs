//! Glob import for every file of this crate: `use crate::prelude::*;`. It
//! re-exports the syntax crate's prelude and adds the binder.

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

pub use crate::binder::*;
pub use crate::flags::*;
pub use submilli_tsc_syntax::prelude::*;
