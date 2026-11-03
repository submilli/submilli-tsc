//! Control flow analysis: the type of a reference at a point of the flow graph that
//! the binder built.
//!
//! PORT: Go `*FlowState` is `&mut FlowState` (see `FlowState`), so flow
//! functions take `f: &mut FlowState<'a>`.

pub(crate) mod assertions;
pub(crate) mod assigned_types;
pub(crate) mod assignments;
pub(crate) mod evolving_arrays;
pub(crate) mod narrowing;
pub(crate) mod reachability;
pub(crate) mod references;
pub(crate) mod switches;
pub(crate) mod walk;

pub use assertions::*;
pub use assigned_types::*;
pub use assignments::*;
pub use evolving_arrays::*;
pub use narrowing::*;
pub use reachability::*;
pub use references::*;
pub use switches::*;
pub use walk::*;
