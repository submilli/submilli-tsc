//! Checks of declarations other than classes, and of type nodes. Types of
//! declarations are `checker/types`.

pub(crate) mod functions;
pub(crate) mod modules;
pub(crate) mod signatures;
pub(crate) mod type_nodes;

pub use functions::*;
pub use modules::*;
pub use signatures::*;
pub use type_nodes::*;
