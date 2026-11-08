//! The runtime's declarations that the facade checks with (INT-002, D-104):
//! `crates/submilli-tsc/declarations` holds upstream's prelude, host and
//! core standard-library declarations at the pin
//! (`cached_runtime_package_declarations()`'s first two lists and
//! `stdlib_package_declarations()`), one serde JSON file each, in
//! upstream's order. This test fails when a file differs from upstream's
//! serialization, when one is missing, or when the directory holds another;
//! with `SUBMILLI_TSC_WRITE_DECLARATIONS=1` it writes them instead (at a
//! pin bump). The facade's own tests check that it embeds exactly these
//! files.

mod common;

use std::path::{Path, PathBuf};

use submilli_tsc_contract_parity::up;

/// The directory the facade embeds.
fn declarations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../submilli-tsc/declarations")
}

/// The files the directory must hold: each group's declarations, by path
/// below the directory, with upstream's serialization.
fn expected() -> Vec<(String, String)> {
    let (prelude, host, _internal) = up::runtime::prelude::cached_runtime_package_declarations();
    let stdlib = up::runtime::stdlib_package_declarations();
    let groups: [(&str, &[up::PackageDeclaration]); 3] =
        [("prelude", prelude), ("host", host), ("stdlib", &stdlib)];
    let mut files = Vec::new();
    for (group, declarations) in groups {
        for (index, declaration) in declarations.iter().enumerate() {
            let name = declaration.package_name.replace(':', "-");
            let json = serde_json::to_string_pretty(declaration).expect("serializes");
            files.push((
                format!("{group}/{index:02}-{name}.json"),
                format!("{json}\n"),
            ));
        }
    }
    files
}

fn present(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for group in std::fs::read_dir(dir).expect("the declarations directory") {
        let group = group.expect("an entry");
        for file in std::fs::read_dir(group.path()).expect("a group directory") {
            let file = file.expect("an entry");
            found.push(format!(
                "{}/{}",
                group.file_name().to_string_lossy(),
                file.file_name().to_string_lossy()
            ));
        }
    }
    found.sort();
    found
}

#[test]
fn the_facades_runtime_declarations_are_upstreams() {
    let dir = declarations_dir();
    let expected = expected();
    assert!(expected.len() > 15, "{} declarations", expected.len());
    if std::env::var_os("SUBMILLI_TSC_WRITE_DECLARATIONS").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
        for (path, json) in &expected {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().expect("a group")).expect("a directory");
            std::fs::write(path, json).expect("written");
        }
    }
    let mut names: Vec<String> = expected.iter().map(|(path, _)| path.clone()).collect();
    names.sort();
    assert_eq!(present(&dir), names, "the files of {}", dir.display());
    for (path, json) in &expected {
        let ours = std::fs::read_to_string(dir.join(path)).expect("readable");
        assert!(
            ours == *json,
            "{path} differs from upstream's at the pin; rerun with SUBMILLI_TSC_WRITE_DECLARATIONS=1\n{}",
            common::first_difference(&ours, json)
        );
    }
}
