//! The checker (Go `internal/checker`). One `Checker` holds the types of a
//! program; a `Checker` borrows the `Program` and lives beside it
//! (`docs/architecture.md`). Each directory owns one concern.

pub(crate) mod calls;
pub(crate) mod classes;
pub(crate) mod declarations;
pub(crate) mod display;
pub mod exports;
pub(crate) mod expressions;
pub mod extras;
pub mod flat_map;
pub(crate) mod flow;
pub mod fnfields;
pub(crate) mod globals;
pub(crate) mod grammar;
pub(crate) mod inference;
pub(crate) mod instantiation;
pub mod jsdoc;
pub mod links;
// SUBMILLI INTERVENTION (D-143): the profile hooks' module, Submilli's,
// declared and re-exported (`pub use profile::*` below); Go: none.
pub mod profile;
pub(crate) mod relations;
pub(crate) mod reporting;
pub mod services;
pub(crate) mod state;
pub(crate) mod statements;
pub(crate) mod symbols;
// SUBMILLI INTERVENTION (D-156): the typed facts' module, Submilli's,
// declared and re-exported (`pub use typed_facts::*` below); Go: none.
pub mod typed_facts;
pub mod types;
pub(crate) mod utilities;
pub(crate) mod work;

pub use calls::*;
pub use classes::*;
pub use declarations::*;
pub use display::*;
pub use exports::*;
pub use expressions::*;
pub use extras::*;
pub use flat_map::*;
pub use flow::*;
pub use globals::*;
pub use grammar::*;
pub use inference::*;
pub use instantiation::*;
pub use jsdoc::*;
pub use links::*;
pub use profile::*;
pub use relations::*;
pub use reporting::*;
pub use services::*;
pub use state::*;
pub use statements::*;
pub use symbols::*;
pub use typed_facts::*;
pub use types::*;
pub use utilities::*;
