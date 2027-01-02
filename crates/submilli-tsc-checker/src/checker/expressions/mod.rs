//! Checks of expressions: `check_expression` and each expression form. Calls are
//! `checker/calls`, and reference types come from `checker/flow`.

pub(crate) mod array_literals;
pub(crate) mod binary;
pub(crate) mod const_context;
pub(crate) mod contextual;
pub(crate) mod contextual_infos;
pub(crate) mod element_access;
pub(crate) mod entry;
pub(crate) mod functions;
pub(crate) mod identifiers;
pub(crate) mod object_literals;
pub(crate) mod operators;
pub(crate) mod primary;
pub(crate) mod property_access;
pub(crate) mod this;
pub(crate) mod type_assertions;

pub use array_literals::*;
pub use binary::*;
pub use const_context::*;
pub use contextual::*;
pub use contextual_infos::*;
pub use element_access::*;
pub use entry::*;
pub use functions::*;
pub use identifiers::*;
pub use object_literals::*;
pub use operators::*;
pub use primary::*;
pub use property_access::*;
pub use this::*;
pub use type_assertions::*;
