//! Type display: the node builder turns types and symbols into nodes, and the
//! printer prints those, which keeps diagnostic text byte-identical to the pin
//! (D-004).
//!
//! Relater pattern: `NodeBuilderImpl` methods are `impl Checker` methods that take
//! `b: &Rc<RefCell<NodeBuilderImpl<'a>>>`. No `RefCell` borrow of `b` is held
//! across a Checker call or a tracker call.

pub(crate) mod builder;
pub(crate) mod builder_types;
pub(crate) mod hover;
pub(crate) mod members;
pub(crate) mod node_builder;
pub(crate) mod node_copy;
pub(crate) mod printing;
pub(crate) mod pseudo_type_nodes;
pub(crate) mod scopes;
pub(crate) mod signatures;
pub(crate) mod symbol_tracker;
pub(crate) mod type_nodes;

pub use builder::*;
pub use builder_types::*;
pub use hover::*;
pub use members::*;
pub use node_builder::*;
pub use node_copy::*;
pub use printing::*;
pub use pseudo_type_nodes::*;
pub use scopes::*;
pub use signatures::*;
pub use symbol_tracker::*;
pub use type_nodes::*;
