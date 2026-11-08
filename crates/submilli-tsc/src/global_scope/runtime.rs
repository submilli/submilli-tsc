//! The runtime's own declarations, which the entry points of `compile`
//! check with (upstream's `front_end_with_transitive` passes the prelude and
//! host lists of `cached_runtime_package_declarations()` and
//! `stdlib_package_declarations()` to inference): upstream's values at the
//! contract pin, serialized as serde JSON in `declarations/` (one file
//! each, in upstream's order), embedded here and read on each compile. The
//! parity harness regenerates the files and fails when they differ from
//! upstream's (`tests/runtime_declarations.rs`, D-104).
//!
//! Upstream's third list, the internal host packages (`submilli:json`,
//! `submilli:mcp`, `submilli:tools`, the second `submilli:number`), is
//! codegen's: inference never sees it, so it is not here (D-104).

use submilli_tsc_contract::PackageDeclaration;
use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};

/// The JSON of `submilli:prelude`.
const PRELUDE: &str = include_str!("../../declarations/prelude/00-submilli-prelude.json");

/// The JSON of the host packages, in upstream's order.
const HOST: [&str; 2] = [
    include_str!("../../declarations/host/00-submilli-number.json"),
    include_str!("../../declarations/host/01-submilli-temporal.json"),
];

/// The JSON of the core standard library, in upstream's order (alphabetical;
/// upstream's codegen relies on it).
const STDLIB: [&str; 13] = [
    include_str!("../../declarations/stdlib/00-submilli-code.json"),
    include_str!("../../declarations/stdlib/01-submilli-crypto.json"),
    include_str!("../../declarations/stdlib/02-submilli-embedding.json"),
    include_str!("../../declarations/stdlib/03-submilli-fs.json"),
    include_str!("../../declarations/stdlib/04-submilli-git.json"),
    include_str!("../../declarations/stdlib/05-submilli-http.json"),
    include_str!("../../declarations/stdlib/06-submilli-llm.json"),
    include_str!("../../declarations/stdlib/07-submilli-secrets.json"),
    include_str!("../../declarations/stdlib/08-submilli-security.json"),
    include_str!("../../declarations/stdlib/09-submilli-session.json"),
    include_str!("../../declarations/stdlib/10-submilli-url.json"),
    include_str!("../../declarations/stdlib/11-submilli-uuid.json"),
    include_str!("../../declarations/stdlib/12-submilli-variables.json"),
];

/// The runtime's declarations of one compile, owned by it.
#[derive(Debug)]
pub(crate) struct RuntimeDeclarations {
    /// `submilli:prelude`.
    pub(crate) prelude: PackageDeclaration,
    /// `submilli:number` and `submilli:temporal`.
    pub(crate) host: Vec<PackageDeclaration>,
    /// The core standard library.
    pub(crate) stdlib: Vec<PackageDeclaration>,
}

impl RuntimeDeclarations {
    /// Reads the embedded declarations.
    ///
    /// # Errors
    ///
    /// An internal failure when an embedded file does not read as a
    /// declaration, which the facade's tests rule out.
    pub(crate) fn read() -> Result<Self, CompilerFailure> {
        Ok(Self {
            prelude: parse(PRELUDE)?,
            host: HOST
                .iter()
                .map(|json| parse(json))
                .collect::<Result<_, _>>()?,
            stdlib: STDLIB
                .iter()
                .map(|json| parse(json))
                .collect::<Result<_, _>>()?,
        })
    }

    /// The declarations upstream's `compile` entry points infer with: the
    /// prelude, the host packages and the standard library, in that order.
    pub(crate) fn packages(&self) -> Vec<&PackageDeclaration> {
        std::iter::once(&self.prelude)
            .chain(&self.host)
            .chain(&self.stdlib)
            .collect()
    }
}

/// The core standard library alone, in upstream's order
/// (`stdlib_package_declarations()`).
///
/// # Errors
///
/// As [`RuntimeDeclarations::read`].
pub(crate) fn stdlib() -> Result<Vec<PackageDeclaration>, CompilerFailure> {
    STDLIB.iter().map(|json| parse(json)).collect()
}

fn parse(json: &str) -> Result<PackageDeclaration, CompilerFailure> {
    serde_json::from_str(json).map_err(|error| CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("an embedded runtime declaration does not read: {error}"),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// The files of `declarations/`, which the parity harness keeps equal to
    /// upstream's, by path below it.
    fn files() -> Vec<String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("declarations");
        let mut found = Vec::new();
        for group in std::fs::read_dir(&dir).unwrap() {
            let group = group.unwrap();
            for file in std::fs::read_dir(group.path()).unwrap() {
                let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
                found.push(text);
            }
        }
        found.sort();
        found
    }

    #[test]
    fn every_file_of_the_directory_is_embedded_once() {
        let mut embedded: Vec<String> = std::iter::once(PRELUDE)
            .chain(HOST)
            .chain(STDLIB)
            .map(str::to_string)
            .collect();
        embedded.sort();
        assert_eq!(embedded, files());
    }

    #[test]
    fn the_embedded_declarations_read_in_upstreams_groups() {
        let runtime = RuntimeDeclarations::read().unwrap();
        assert_eq!(runtime.prelude.package_name, "submilli:prelude");
        let host: Vec<&str> = runtime
            .host
            .iter()
            .map(|declaration| declaration.package_name.as_str())
            .collect();
        assert_eq!(host, ["submilli:number", "submilli:temporal"]);
        let names: Vec<String> = stdlib()
            .unwrap()
            .into_iter()
            .map(|declaration| declaration.package_name)
            .collect();
        assert_eq!(names.len(), 13);
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "{names:?}");
        assert_eq!(runtime.packages().len(), 16);
    }
}
