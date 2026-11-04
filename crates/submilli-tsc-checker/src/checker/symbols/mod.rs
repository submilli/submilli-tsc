//! Symbols as the checker sees them: tables and merging, name lookup, aliases,
//! exports, external modules and what a location refers to.

pub(crate) mod accessibility;
pub(crate) mod aliases;
pub(crate) mod at_location;
pub(crate) mod declaration_visibility;
pub(crate) mod exports;
pub(crate) mod external_modules;
pub(crate) mod name_lookup;
pub(crate) mod name_resolver;
pub(crate) mod references;
pub(crate) mod tables;

pub use accessibility::*;
pub use aliases::*;
pub use at_location::*;
pub use exports::*;
pub use external_modules::*;
pub use name_lookup::*;
pub use name_resolver::*;
pub use references::*;
pub use tables::*;
