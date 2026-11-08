//! Shared helpers of the facade's integration tests.

#![allow(dead_code, clippy::unwrap_used)]

use submilli_tsc_contract::PackageDeclaration;

/// The runtime's prelude, host and standard-library declarations at the
/// contract pin (`declarations/`, kept equal to upstream's by the parity
/// harness), which upstream's callers pass to inference with their own.
pub fn runtime() -> Vec<PackageDeclaration> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("declarations");
    let mut declarations = Vec::new();
    for group in ["prelude", "host", "stdlib"] {
        let mut files: Vec<_> = std::fs::read_dir(dir.join(group))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let json = std::fs::read_to_string(file).unwrap();
            declarations.push(serde_json::from_str(&json).unwrap());
        }
    }
    declarations
}
