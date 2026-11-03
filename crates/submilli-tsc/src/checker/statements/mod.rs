//! Checks of statements and of a source file as a whole.

pub(crate) mod control_flow;
pub(crate) mod source_file;
pub(crate) mod unused;
pub(crate) mod variables;

pub use control_flow::*;
pub use source_file::*;
pub use unused::*;
pub use variables::*;
