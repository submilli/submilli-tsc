//! The parity harness of the runtime contract (INT-001, INT-018, D-094,
//! D-224): upstream's back end at the contract pin over this compiler's
//! output, the engine compiling through this compiler's `FrontEnd`, and the
//! facade's behavior beside the engine's where both decide the same thing.
//!
//! The contract's types are upstream's crate `submilli-front-end`, which the
//! facade and the engine both depend on at the pin, so a tree of ours is
//! the engine's without conversion (`contract` names the crate, `up` the
//! engine).
//!
//! Nothing of this crate ships: it is its own workspace, and only
//! `scripts/check.sh` (`parity`) builds it.

pub use submilli_engine as up;
pub use submilli_front_end as contract;

pub mod curated;
pub mod performance;
pub mod programs;
