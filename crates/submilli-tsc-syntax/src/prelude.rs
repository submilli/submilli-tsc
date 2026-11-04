//! Glob import for every file of this crate: `use crate::prelude::*;`. The
//! preludes of the crates above re-export it and add their own modules.

pub use crate::args;
pub use crate::ast::*;
// Explicit import: `printer::NodeFactory` must not shadow `ast::NodeFactory`.
pub use crate::ast::NodeFactory;
pub use crate::astdata::SyntaxKind;
pub use crate::core::*;
pub use crate::flags::*;
pub use crate::options::*;
pub use crate::printer::*;
pub use crate::scanner_util::*;
pub use indexmap::{IndexMap, IndexSet};
pub use rustc_hash::{FxHashMap, FxHashSet};
pub use std::cell::RefCell;
pub use std::rc::Rc;
pub use submilli_tsc_core::diag;
pub use submilli_tsc_core::go_assert;
pub use submilli_tsc_core::unported;

// Names that more than one glob above exports. Pick one explicitly so the
// globs are not ambiguous.
pub use crate::ast::factory;
