//! Glob import for every file of this crate: `use crate::prelude::*;`. It
//! re-exports the binder crate's prelude and adds the program.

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

pub(crate) use crate::cells::CellAccess;
pub use crate::program::*;
pub use submilli_tsc_binder::prelude::*;
pub use submilli_tsc_core::budget::Budget;
pub use submilli_tsc_core::failure::InternalError;
