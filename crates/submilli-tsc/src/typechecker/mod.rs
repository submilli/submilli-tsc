//! The phase entry points of inference (`infer`), at the engine's module
//! path for them.

pub mod infer;

pub use infer::{infer, infer_package};
