//! A macro with a site in its body. The site counts at each call, in the
//! caller's file, so this module is at zero and carries the graduation deny.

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

#[macro_export]
macro_rules! first_of {
    ($value:expr) => {
        $value.unwrap()
    };
}
