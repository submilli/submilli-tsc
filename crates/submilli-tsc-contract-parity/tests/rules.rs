//! The engine's Submilli rules, capability derivation and authority
//! analysis on our tree (INT-008, D-125, D-225): upstream's tests of them
//! at the contract pin, each of its sources compiled through both front
//! ends (`harness`). On each tree the engine runs what it runs on any front
//! end's tree; what it gives on ours must be what it gives on its own front
//! end's, and upstream's assertions hold of ours.
//!
//! Ported: the tests of `typechecker/rules/*` and `authority.rs` that
//! compile a source through a front end (the modules below, each noting
//! what it leaves out and why: a test of a rule's internal helper over
//! types or trees it builds by hand reads no front end's output). The
//! rules' package fixtures are `fixtures` below, and the calls of virtual
//! packages, which upstream tests only in its emitter, `virtual_calls`.
//!
//! Left out whole (D-763): the tests of the private modules `check_calls`
//! and `declarations` (helpers the rules share, called directly on a tree),
//! of `exported_signature_types` (a declaration built by hand), and of the
//! engine's copies of TypeScript's rules (`missing_return`, `unreachable`,
//! `return_outside_function`, `fallthrough`, `definite_assignment`), which
//! `check_*_submilli` does not run on any front end's tree: this checker
//! reports them as the pin does (`submilli-tsc/tests/typescript_rules.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;
#[path = "rules/harness.rs"]
mod harness;

// The names upstream's tests reach as `crate::…`: the engine's, and the
// shim's entry points in place of the engine's own.
#[allow(unused_imports)]
use harness::{check, compile_package, compile_package_with_transitive};
#[allow(unused_imports)]
use submilli_tsc_contract_parity::up::*;

#[path = "rules/authority.rs"]
mod authority;
#[path = "rules/callable_arity.rs"]
mod callable_arity;
#[path = "rules/capability_consistency.rs"]
mod capability_consistency;
#[path = "rules/check_discipline.rs"]
mod check_discipline;
#[path = "rules/curated.rs"]
mod curated;
#[path = "rules/doc_consistency.rs"]
mod doc_consistency;
#[path = "rules/exhaustive_switch.rs"]
mod exhaustive_switch;
#[path = "rules/finalizers.rs"]
mod finalizers;
#[path = "rules/fixtures.rs"]
mod fixtures;
#[path = "rules/main_entry.rs"]
mod main_entry;
#[path = "rules/public_entry.rs"]
mod public_entry;
#[path = "rules/super_call.rs"]
mod super_call;
#[path = "rules/virtual_calls.rs"]
mod virtual_calls;
