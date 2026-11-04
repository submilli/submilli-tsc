//! The frontend modules at their paths before the crate split: the program
//! crate's `frontend` (with the syntax and core crates' parts), the diagnostic
//! writer of the command line, and the frontend prelude of the whole compiler.

pub use submilli_tsc_program::frontend::*;
pub mod diagnosticwriter;
pub mod prelude;
