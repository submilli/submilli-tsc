//! Glob import for frontend files: `use crate::frontend::prelude::*;`. It
//! adds the frontend modules to the crate prelude. Names that exist in both
//! are picked explicitly below.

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

pub use crate::diagnostics::Message;
pub use crate::frontend::bundled::*;
pub use crate::frontend::core_ext::*;
pub use crate::frontend::json::*;
pub use crate::frontend::parser::*;
pub use crate::frontend::scanner::*;
pub use crate::frontend::semver::*;
pub use crate::frontend::tspath::*;
pub use crate::frontend::vfs::*;
pub use crate::prelude::*;

// Names that exist in both the crate prelude and the frontend.
pub use crate::frontend::parser::jsdoc;
pub use crate::frontend::parser::utilities;
