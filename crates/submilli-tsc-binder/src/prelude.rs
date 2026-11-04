//! Glob import for every file of this crate: `use crate::prelude::*;`. It
//! re-exports the syntax crate's prelude and adds the binder.

pub use crate::binder::*;
pub use crate::flags::*;
pub use submilli_tsc_syntax::prelude::*;
