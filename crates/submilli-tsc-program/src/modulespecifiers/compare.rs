//! Port of modulespecifiers/compare.go.
//!
//! Compares specifiers by their path components.

use crate::prelude::*;

// Go: modulespecifiers/compare.go:7 CountPathComponents
pub fn count_path_components(path: &str) -> usize {
    path.strip_prefix("./").unwrap_or(path).matches('/').count()
}
