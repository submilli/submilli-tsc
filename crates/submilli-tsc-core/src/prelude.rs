//! Glob import for every file of this crate: `use crate::prelude::*;`. The
//! syntax crate's prelude does not re-export it; it names these items again
//! at the paths of the syntax crate.

pub use crate::astdata::SyntaxKind;
pub use crate::byte_text::*;
pub use crate::diag;
pub use crate::go_assert;
pub use crate::panic_value::*;
pub use crate::unported;
pub use indexmap::{IndexMap, IndexSet};
pub use rustc_hash::{FxHashMap, FxHashSet};
pub use std::cell::RefCell;
pub use std::rc::Rc;
