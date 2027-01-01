//! Upstream's curated packages at the contract pin (INT-009, D-773): each
//! package of `submilli.toml` (`packages/<name>/`, its modules the files of
//! `src/`, rooted at `lib`), with the build settings upstream's own tests
//! give the two packages that require one (`tests/doc_examples.rs`).
//!
//! The packages are read from the reference checkout of upstream
//! (`~/git/submilli-public`, or `$SUBMILLI_PUBLIC_DIR`) at the pin, by `git
//! archive` (never its working tree): the engine's release holds none of
//! them (D-994).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use submilli_front_end::ModulePath;

/// A curated package.
pub struct Curated {
    pub name: String,
    /// The names of the curated packages it needs.
    pub dependencies: Vec<String>,
    pub modules: Vec<(ModulePath, String)>,
    /// The overrides of its `config` module.
    pub config: BTreeMap<String, String>,
}

/// The curated packages, each after those it needs, read from upstream's
/// files at the pin, which are written under `root`.
pub fn packages(root: &Path) -> Vec<Curated> {
    export(root);
    let mut listed = manifest(root);
    let mut packages: Vec<Curated> = Vec::new();
    // A package whose dependencies are all there, first in the manifest's
    // order.
    while !listed.is_empty() {
        let next = listed
            .iter()
            .position(|package| {
                package
                    .dependencies
                    .iter()
                    .all(|name| packages.iter().any(|there| there.name == *name))
            })
            .expect("no cycle of curated packages");
        let next = listed.remove(next);
        packages.push(Curated {
            modules: modules(&root.join(&next.path).join("src")),
            config: settings(&next.name),
            name: next.name,
            dependencies: next.dependencies,
        });
    }
    packages
}

/// A package as `submilli.toml` lists it.
struct Listed {
    name: String,
    path: String,
    dependencies: Vec<String>,
}

/// The value of `key = "…"` on `line`.
fn quoted(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    Some(rest.trim().trim_matches('"').to_string())
}

/// The packages `submilli.toml` lists, with their names, paths and
/// dependencies (the only keys read).
fn manifest(root: &Path) -> Vec<Listed> {
    let text = std::fs::read_to_string(root.join("submilli.toml")).expect("submilli.toml");
    let mut packages: Vec<Listed> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            packages.push(Listed {
                name: String::new(),
                path: String::new(),
                dependencies: Vec::new(),
            });
        } else if let Some(package) = packages.last_mut() {
            if let Some(name) = quoted(line, "name") {
                package.name = name;
            } else if let Some(path) = quoted(line, "path") {
                package.path = path;
            } else if let Some(list) = line
                .strip_prefix("dependencies")
                .and_then(|rest| rest.trim_start().strip_prefix('='))
            {
                package.dependencies = list
                    .trim()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(',')
                    .map(|name| name.trim().trim_matches('"').to_string())
                    .filter(|name| !name.is_empty())
                    .collect();
            }
        }
    }
    packages
}

/// The modules of a package's `src/`: each `.ts` file by its path without
/// its extension, as upstream's builder discovers them.
fn modules(src: &Path) -> Vec<(ModulePath, String)> {
    let mut found = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("a source directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ts") {
                let module = path
                    .strip_prefix(src)
                    .expect("under src")
                    .with_extension("")
                    .to_str()
                    .expect("a module name")
                    .replace('\\', "/");
                let source = std::fs::read_to_string(&path).expect("a module");
                found.push((ModulePath::from(module.as_str()), source));
            }
        }
    }
    found.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    found
}

/// The required build settings, as upstream's own tests set them
/// (`crates/submilli-build/tests/doc_examples.rs` at the pin).
fn settings(package: &str) -> BTreeMap<String, String> {
    let setting = match package {
        "@submilli/salesforce" => Some(("orgUrl", "https://example.my.salesforce.com")),
        "@submilli/zendesk" => Some(("accountUrl", "https://example.zendesk.com")),
        _ => None,
    };
    setting
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .into_iter()
        .collect()
}

/// The contract pin: `CONTRACT_PIN` of `scripts/fetch-references.sh`.
fn contract_pin() -> String {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/fetch-references.sh"
    );
    let text = std::fs::read_to_string(script).expect("scripts/fetch-references.sh");
    text.lines()
        .find_map(|line| line.strip_prefix("CONTRACT_PIN="))
        .expect("a CONTRACT_PIN")
        .to_string()
}

/// Writes `submilli.toml` and `packages/` of upstream at the pin under
/// `root`, which they are alone in.
fn export(root: &Path) {
    let pin = contract_pin();
    let checkout = std::env::var_os("SUBMILLI_PUBLIC_DIR").map_or_else(
        || {
            let home = std::env::var_os("HOME").expect("HOME");
            Path::new(&home).join("git/submilli-public")
        },
        PathBuf::from,
    );
    // (An earlier run's, maybe of another pin.)
    if root.exists() {
        std::fs::remove_dir_all(root).expect("the earlier copy removed");
    }
    std::fs::create_dir_all(root).expect("a directory for the copy");
    let archive = Command::new("git")
        .arg("-C")
        .arg(&checkout)
        .args(["archive", "--format=tar", "-o"])
        .arg(root.join("curated.tar"))
        .args([pin.as_str(), "submilli.toml", "packages"])
        .status()
        .expect("git");
    assert!(
        archive.success(),
        "no upstream at {pin} in {}: run scripts/fetch-references.sh",
        checkout.display()
    );
    let unpacked = Command::new("tar")
        .args(["-x", "-f", "curated.tar"])
        .current_dir(root)
        .status()
        .expect("tar");
    assert!(unpacked.success(), "tar failed");
}
