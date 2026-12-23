//! Upstream's curated packages through both front ends (INT-009, D-773):
//! each package of `submilli.toml` at the contract pin (`packages/<name>/`,
//! its modules the files of `src/`, rooted at `lib`), compiled as upstream's
//! package builder compiles it (`submilli-build`'s `compile_package`: the
//! core standard library, the runtime's declarations, its declared
//! dependencies, the build settings upstream's own tests give the two
//! packages that require one, `tests/doc_examples.rs`), in the order of
//! its dependencies.
//! The engine's rules, capability derivation and authority analysis on our
//! tree are compared with what they give on its own front end's, item by
//! item (`harness::compare_curated`).
//!
//! The packages are read from the reference checkout of upstream
//! (`~/git/submilli-public`, or `$SUBMILLI_PUBLIC_DIR`) at the pin, by `git
//! archive` (never its working tree): the engine's release holds none of
//! them (D-994).
//!
//! Every difference, and every error of our check, is a line of
//! `curated-outcomes.tsv`, `<package>\t<part>\t<item>\t<cause>`, where
//! `<part>` is `errors` (our check's error) or the part of the engine's
//! results that differs (`rules`, `compiles`, `capabilities`,
//! `authority`), and `<cause>` names its record (an issue of
//! `docs/issues.md`, a row of `docs/divergences.md`, or an item of the
//! adoption list of `docs/integration-proof.md`). The test fails on a
//! difference the file does not list, and on a listed one that is gone.
//! `CURATED_PRINT=1` prints what it finds as such lines, causes left `?`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use submilli_front_end::{ModulePath, PackageDeclaration};

use crate::harness::{Part, compare_curated};

/// The listed differences.
const OUTCOMES: &str = include_str!("curated-outcomes.tsv");

/// How many curated packages there are at least: one that goes missing is
/// noticed.
const PACKAGES_AT_LEAST: usize = 27;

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

/// `submilli.toml` and `packages/` of upstream at the pin, written under
/// this test's own directory.
fn upstream_root() -> PathBuf {
    let pin = contract_pin();
    let checkout = std::env::var_os("SUBMILLI_PUBLIC_DIR").map_or_else(
        || {
            let home = std::env::var_os("HOME").expect("HOME");
            Path::new(&home).join("git/submilli-public")
        },
        PathBuf::from,
    );
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("curated");
    // (An earlier run's, maybe of another pin.)
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("the earlier copy removed");
    }
    std::fs::create_dir_all(&root).expect("a directory for the copy");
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
        .current_dir(&root)
        .status()
        .expect("tar");
    assert!(unpacked.success(), "tar failed");
    root
}

/// A curated package of `submilli.toml`.
struct Curated {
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
fn manifest(root: &Path) -> Vec<Curated> {
    let text = std::fs::read_to_string(root.join("submilli.toml")).expect("submilli.toml");
    let mut packages: Vec<Curated> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            packages.push(Curated {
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

fn part_name(part: Part) -> &'static str {
    match part {
        Part::Rules => "rules",
        Part::Compiles => "compiles",
        Part::Capabilities => "capabilities",
        Part::Authority => "authority",
    }
}

/// The listed lines, by package, part and item, each with its cause. A
/// package, part and item listed twice fails: one cause would hide the
/// other.
fn outcomes() -> BTreeMap<(String, String, String), String> {
    let mut listed = BTreeMap::new();
    for line in OUTCOMES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 4, "a line of four fields: {line}");
        assert!(
            !fields[3].trim().is_empty() && fields[3] != "?",
            "a line with no cause: {line}"
        );
        let key = (
            fields[0].to_string(),
            fields[1].to_string(),
            fields[2].to_string(),
        );
        assert!(
            listed.insert(key, fields[3].to_string()).is_none(),
            "a line listed twice: {line}"
        );
    }
    listed
}

/// Our errors as `errors` items: one an error, with how many times our
/// check gives it where that is more than once, so that a repeated error
/// is a line apart from a single one.
fn error_items(errors: &[String]) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for error in errors {
        let count = counts.entry(field(error)).or_default();
        *count = count.saturating_add(1);
    }
    counts
        .into_iter()
        .map(|(error, count)| {
            if count > 1 {
                format!("{error} (x{count})")
            } else {
                error
            }
        })
        .collect()
}

/// A field of a line: no tab or line break.
fn field(text: &str) -> String {
    text.replace(['\t', '\n'], " ")
}

#[test]
fn upstreams_curated_packages_give_the_engines_results_on_our_tree() {
    let root = upstream_root();
    let packages = manifest(&root);
    assert!(
        packages.len() >= PACKAGES_AT_LEAST,
        "{} curated packages",
        packages.len()
    );
    let listed = outcomes();
    let print = std::env::var_os("CURATED_PRINT").is_some();
    let mut found: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut ours: BTreeMap<String, PackageDeclaration> = BTreeMap::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    // In the order of their dependencies: a package whose dependencies are
    // all compiled, first in the manifest's order.
    while done.len() < packages.len() {
        let next = packages
            .iter()
            .find(|package| {
                !done.contains(&package.name)
                    && package
                        .dependencies
                        .iter()
                        .all(|dependency| done.contains(dependency))
            })
            .expect("no cycle of curated packages");
        done.insert(next.name.clone());
        let dependencies: Vec<PackageDeclaration> = next
            .dependencies
            .iter()
            .map(|dependency| {
                ours.get(dependency)
                    .cloned()
                    .unwrap_or_else(|| panic!("{dependency}, which {} needs, built", next.name))
            })
            .collect();
        let src = root.join(&next.path).join("src");
        let (compared, declaration) = compare_curated(
            &next.name,
            modules(&src),
            dependencies,
            settings(&next.name),
        );
        if let Some(declaration) = declaration {
            ours.insert(next.name.clone(), declaration);
        }
        for error in error_items(&compared.our_errors) {
            found.insert((next.name.clone(), "errors".to_string(), error));
        }
        for (part, item) in &compared.items {
            found.insert((next.name.clone(), part_name(*part).to_string(), field(item)));
        }
    }
    if print {
        for (package, part, item) in &found {
            let cause = listed
                .get(&(package.clone(), part.clone(), item.clone()))
                .map_or("?", String::as_str);
            println!("CURATED\t{package}\t{part}\t{item}\t{cause}");
        }
    }
    let unlisted: Vec<String> = found
        .iter()
        .filter(|key| !listed.contains_key(*key))
        .map(|(package, part, item)| format!("{package}\t{part}\t{item}"))
        .collect();
    let gone: Vec<String> = listed
        .keys()
        .filter(|key| !found.contains(*key))
        .map(|(package, part, item)| format!("{package}\t{part}\t{item}"))
        .collect();
    assert!(
        unlisted.is_empty() && gone.is_empty(),
        "differences no line lists:\n{}\n\nlisted differences that are gone:\n{}",
        unlisted.join("\n"),
        gone.join("\n")
    );
}

/// Our errors (INT-009): an error our check gives twice is one item that
/// says so, apart from the same error given once.
#[test]
fn a_repeated_error_of_ours_is_an_item_apart() {
    let one = "lib:3: m".to_string();
    assert_eq!(error_items(std::slice::from_ref(&one)), vec![one.clone()]);
    assert_eq!(
        error_items(&[one.clone(), one.clone()]),
        vec!["lib:3: m (x2)".to_string()]
    );
    assert_eq!(
        error_items(&["lib:3: a\tb".to_string()]),
        vec!["lib:3: a b".to_string()]
    );
}
