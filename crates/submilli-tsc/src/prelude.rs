//! Glob import for every port file: `use crate::prelude::*;`.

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

pub use crate::args;
pub use crate::ast::*;
// Explicit import: `printer::NodeFactory` must not shadow `ast::NodeFactory`.
pub use crate::ast::NodeFactory;
pub use crate::astdata::SyntaxKind;
pub use crate::binder::*;
pub use crate::checker::*;
pub use crate::core::*;
pub use crate::diag;
pub use crate::evaluator::*;
pub use crate::flags::*;
pub use crate::go_assert;
pub use crate::options::*;
pub use crate::printer::*;
pub use crate::program::*;
pub use crate::pseudochecker;
pub use crate::scanner_util::*;
pub use crate::unported;
pub use indexmap::{IndexMap, IndexSet};
pub use rustc_hash::{FxHashMap, FxHashSet};
pub use std::cell::RefCell;
pub use std::rc::Rc;

// Names that more than one glob above exports. Pick one explicitly so the
// globs are not ambiguous.
pub use crate::ast::factory;
pub use crate::checker::{TypeMapperKind, types};
