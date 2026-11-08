//! Upstream's `typechecker` module path: the phase entry points of
//! inference (`infer`).

pub mod infer;

pub use infer::{infer, infer_package};
