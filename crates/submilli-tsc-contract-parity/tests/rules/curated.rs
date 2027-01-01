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
use std::path::Path;

use submilli_front_end::PackageDeclaration;
use submilli_tsc_contract_parity::curated;

use crate::harness::{Part, compare_curated};

/// The listed differences.
const OUTCOMES: &str = include_str!("curated-outcomes.tsv");

/// How many curated packages there are at least: one that goes missing is
/// noticed.
const PACKAGES_AT_LEAST: usize = 27;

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
    let packages = curated::packages(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("curated"));
    assert!(
        packages.len() >= PACKAGES_AT_LEAST,
        "{} curated packages",
        packages.len()
    );
    let listed = outcomes();
    let print = std::env::var_os("CURATED_PRINT").is_some();
    let mut found: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut ours: BTreeMap<String, PackageDeclaration> = BTreeMap::new();
    for next in packages {
        let dependencies: Vec<PackageDeclaration> = next
            .dependencies
            .iter()
            .map(|dependency| {
                ours.get(dependency)
                    .cloned()
                    .unwrap_or_else(|| panic!("{dependency}, which {} needs, built", next.name))
            })
            .collect();
        let (compared, declaration) =
            compare_curated(&next.name, next.modules, dependencies, next.config);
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
