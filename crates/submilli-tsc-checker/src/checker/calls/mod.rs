//! Call-like expressions: resolving a signature for a call, `new`, a tagged
//! template or `instanceof`, and reporting why none applies.

pub(crate) mod arguments;
pub(crate) mod errors;
pub(crate) mod expressions;
pub(crate) mod resolution;

pub use arguments::*;
pub use errors::*;
pub use expressions::*;
pub use resolution::*;
