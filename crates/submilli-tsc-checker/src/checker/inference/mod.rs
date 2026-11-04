//! Type argument inference: inference contexts, the walk that collects candidates,
//! and the choice among them.
//!
//! PORT: Go `*InferenceInfo` is an index into
//! `inference_contexts[ctx].inferences` (see `docs/architecture.md`). Go functions that
//! take a standalone `*InferenceInfo` take `(ctx: InferenceContextId,
//! index: usize)`. Go functions that take `[]*InferenceInfo` take the
//! `InferenceContextId` that owns the list.

pub(crate) mod candidates;
pub(crate) mod context;
pub(crate) mod from_types;
pub(crate) mod reverse_mapped;
pub(crate) mod state;
pub(crate) mod to_targets;

pub use candidates::*;
pub use context::*;
pub use from_types::*;
pub use reverse_mapped::*;
pub use state::*;
pub use to_targets::*;
