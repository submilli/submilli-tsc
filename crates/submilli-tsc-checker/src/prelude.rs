//! Glob import for every file of this crate: `use crate::prelude::*;`. It
//! re-exports the program crate's prelude and adds the checker.

pub use crate::checker::*;
pub use crate::evaluator::*;
pub use crate::flags::*;
pub use crate::program::*;
pub use crate::pseudochecker;
pub use submilli_tsc_program::prelude::*;

// Names that more than one glob above exports. Pick one explicitly so the
// globs are not ambiguous.
pub use crate::checker::{TypeMapperKind, types};
pub use submilli_tsc_syntax::ast::NodeFactory;
pub use submilli_tsc_syntax::ast::factory;
