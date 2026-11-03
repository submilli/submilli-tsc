//! Grammar checks that the parser leaves to the checker (Go
//! `checker/grammarchecks.go`). They only report.

pub(crate) mod declarations;
pub(crate) mod expressions;
pub(crate) mod modifiers;
pub(crate) mod modules;
pub(crate) mod statements;

pub use declarations::*;
pub use expressions::*;
pub use modifiers::*;
pub use modules::*;
pub use statements::*;
