//! Type relations: identity, subtype, assignability and comparability
//! (Go `checker/relater.go`).

pub(crate) mod discriminants;
pub(crate) mod elaboration;
pub(crate) mod excess_properties;
pub(crate) mod identity;
pub(crate) mod keys;
pub(crate) mod members;
pub(crate) mod queries;
pub(crate) mod recursion;
pub(crate) mod relater;
pub(crate) mod reporting;
pub(crate) mod signatures;
pub(crate) mod structured;
pub(crate) mod template_literals;
pub(crate) mod unions;
pub(crate) mod variance;

pub use discriminants::*;
pub use elaboration::*;
pub use excess_properties::*;
pub use identity::*;
pub use keys::*;
pub use members::*;
pub use queries::*;
pub use recursion::*;
pub use relater::*;
pub use reporting::*;
pub use signatures::*;
pub use structured::*;
pub use template_literals::*;
pub use unions::*;
pub use variance::*;
