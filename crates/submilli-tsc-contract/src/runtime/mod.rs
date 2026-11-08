//! Upstream's `runtime` module path, for the few items the carried types'
//! methods use: the virtual packages' names (`VirtualDispatch`) and the
//! number formatting of literal types (`Type`'s display). Nothing of the
//! runtime itself is here; crate-private.

pub(crate) mod mcp;
pub(crate) mod number;
pub(crate) mod tools;

pub(crate) use mcp::MCP_MODULE_NAME;
pub(crate) use tools::{TOOLS_MODULE_NAME, TOOLS_PACKAGE};
