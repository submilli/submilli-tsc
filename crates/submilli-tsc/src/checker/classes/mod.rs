//! Checks of classes and interfaces: heritage, members, overrides, index
//! constraints, property initialization and member accessibility.

pub(crate) mod accessibility;
pub(crate) mod heritage;
pub(crate) mod members;

pub use accessibility::*;
pub use heritage::*;
pub use members::*;
