//! Syntax queries of Go `ast/utilities.go`: pure functions over nodes and
//! symbols. They compute no type and hold no state. Each submodule owns one kind
//! of question.

pub(crate) mod ancestors;
pub(crate) mod declarations;
pub(crate) mod expressions;
pub(crate) mod js_doc;
pub(crate) mod kinds;
pub(crate) mod modifiers;
pub(crate) mod module_instance;
pub(crate) mod modules;
pub(crate) mod names;
pub(crate) mod positions;

pub use ancestors::*;
pub use declarations::*;
pub use expressions::*;
pub use js_doc::*;
pub use kinds::*;
pub use modifiers::*;
pub use module_instance::*;
pub use modules::*;
pub use names::*;
pub use positions::*;
