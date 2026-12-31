//! Packages through the engine (INT-007, D-167): for every case under
//! `tests/packages/`, a graph of packages and the script that uses them,
//! as upstream's fixture runner holds its package fixtures
//! (`crates/interpreter/tests/fixtures.rs` at the pin, `run_packages_fixture`):
//!
//! - a case is a directory with a `packages.manifest`, one package a line,
//!   `<name> <dir> <deps|-> [root] [upstream] [test=<package>] [overloads=<function>,…] [config:<key>=<value>]…`:
//!   the package `<name>` of the `.ts` files of `<dir>`, each a module by
//!   its path in the directory without its extension (the root module
//!   `lib`), which depends on `<deps>` (comma-separated), compiled with
//!   each `config:` override of its `config` module (`PackageRequest::config`,
//!   none where the line gives none); the entry marked `root` is the
//!   script, one file, that depends on every package, and with `test=` a
//!   test of that package at its path in `<dir>` (`tests/geo.test`), which
//!   imports the package's non-entry modules by relative path, the package
//!   compiled for its tests (`PackageSurface::WithTestModules`); the entry
//!   marked `upstream` compiles through the engine's own front end, as a
//!   package that another compiler built; each function of `overloads=` is
//!   declared as an overloaded one, as a package of another compiler may
//!   declare it (Submilli writes no overloads, row `overloads`): the module
//!   exports its signatures in order as `<function>__1`, `<function>__2`, …,
//!   which the declaration holds as the overloads of `<function>`, whose
//!   body implements them ([`declare_overloads`]);
//! - each package compiles through our front end and the engine
//!   (`compile_package_request` with `TscFrontEnd`), in the order of its
//!   dependencies, against the declarations of its dependencies and,
//!   resolvable but not importable, of the rest of their closure;
//! - the script compiles through our front end against every package's
//!   declaration, and runs with every package linked first, giving what it
//!   states in its leading comment lines (`common::stated`), JavaScript's
//!   result. A script of upstream's fixtures (`tests/packages/upstream/`,
//!   copied from the pin) states nothing: it checks itself with
//!   `assert`, and a run that ends with no result passes, as upstream's
//!   runner passes one that does not trap.
//!
//! Where the engine at the pin rejects our tree or runs it otherwise, the
//! case is listed in the ledger of upstream defects
//! (`tests/lowering/upstream-defects.tsv`, as `packages/<case>`) and held
//! to that failure, as a script of `tests/lowering/` is.
//!
//! An upstream fixture whose TypeScript program does not run to the end
//! with no trap (upstream's dialect that TypeScript rejects, an
//! `expect-error` fixture, a planned refusal, JavaScript's own failure) is
//! listed in `tests/packages/upstream-outcomes.tsv` and held to the
//! outcome it states there (D-723).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::back_end::{
    FRONT_END, PackageOptions, Run, Runtime, check_package_with_options, compile_ours,
    compile_package_ours_with, compile_test_ours, run_compiled_linked, stdlib,
};
use common::ledger::{Ledger, NO_RESULT};
use common::on_big_stack;
use common::stated::Stated;
use submilli_front_end::{
    CheckedPackage, ExportKind, FrontEnd, MethodOverload, ModulePath, PackageDeclaration, Severity,
    ValueKind, ValueSymbol,
};
use submilli_tsc::{Feature, FeaturedFrontEnd, Features, TscFrontEnd};
use submilli_tsc_contract_parity::up;

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/packages");

/// How many cases there are at least: one that goes missing is noticed.
const CASES_AT_LEAST: usize = 148;

/// The outcomes of upstream's fixtures that do not run to the end.
const OUTCOMES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/packages/upstream-outcomes.tsv"
);

/// What a line of [`OUTCOMES`] states of its case.
#[derive(Debug)]
enum Outcome {
    /// Our front end stops with exactly these messages.
    Errors(Vec<String>),
    /// The same, each a planned refusal (STC0025).
    Refused(Vec<String>),
    /// Our front end stops with an internal failure holding the text.
    Failure(String),
    /// The run throws the text, JavaScript's result.
    Throws(String),
    /// The run throws the text, a host this harness does not provide.
    Host(String),
}

/// The planned refusal's wording (STC0025).
const REFUSAL: &str = "this compiler cannot lower ";

impl Outcome {
    /// Whether `run` gives this outcome.
    fn is(&self, run: &Run) -> bool {
        match (self, run) {
            (Self::Errors(messages) | Self::Refused(messages), Run::Refused(reported)) => {
                *reported == format!("{messages:?}")
            }
            (Self::Failure(text), Run::Refused(reported)) => {
                reported.contains("internal compiler failure") && reported.contains(text.as_str())
            }
            (Self::Throws(text) | Self::Host(text), Run::Ran(output)) => output
                .outcome
                .as_ref()
                .is_err_and(|failure| failure.contains(text.as_str())),
            _ => false,
        }
    }
}

/// The lines of [`OUTCOMES`], by case name (as [`name_of`] gives it).
fn outcomes() -> Result<BTreeMap<String, Outcome>, String> {
    let text =
        std::fs::read_to_string(OUTCOMES).map_err(|error| format!("the outcomes: {error}"))?;
    let mut outcomes = BTreeMap::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let [case, kind, detail, why] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!(
                "an outcome is `<case>\\t<outcome>\\t<detail>\\t<why>`: {line}"
            ));
        };
        if why.trim().is_empty() {
            return Err(format!("the outcome of `{case}` says why"));
        }
        // (A message's own `|` is written `\|`.)
        let messages = || {
            detail
                .split(" | ")
                .map(|message| message.replace("\\|", "|"))
                .collect::<Vec<_>>()
        };
        let text = || {
            if detail.trim().is_empty() {
                Err(format!("the outcome of `{case}` names its text"))
            } else {
                Ok(detail.to_string())
            }
        };
        let outcome = match kind {
            "errors" => Outcome::Errors(messages()),
            "refused" => {
                let messages = messages();
                if !messages.iter().all(|message| message.starts_with(REFUSAL)) {
                    return Err(format!(
                        "the outcome of `{case}` is a refusal of each message"
                    ));
                }
                Outcome::Refused(messages)
            }
            "failure" => Outcome::Failure(text()?),
            "throws" => Outcome::Throws(text()?),
            "host" => Outcome::Host(text()?),
            _ => return Err(format!("the outcome of `{case}` is unknown: {kind}")),
        };
        if outcomes
            .insert(format!("packages/{case}"), outcome)
            .is_some()
        {
            return Err(format!("the outcomes list `{case}` twice"));
        }
    }
    Ok(outcomes)
}

/// One entry of a manifest.
struct Entry {
    name: String,
    dir: String,
    deps: Vec<String>,
    is_root: bool,
    /// Whether the engine's own front end compiles it.
    is_upstreams: bool,
    /// Of the root, the package it is a test of.
    test_of: Option<String>,
    /// The functions its declaration overloads.
    overloads: Vec<String>,
    /// The overrides of the package's `config` module, where it has any.
    config: Option<BTreeMap<String, String>>,
}

/// The entries of the manifest at `path`.
fn manifest(path: &Path) -> Result<Vec<Entry>, String> {
    let text = std::fs::read_to_string(path.join("packages.manifest"))
        .map_err(|error| format!("the manifest: {error}"))?;
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, dir, deps, rest @ ..] = fields.as_slice() else {
            return Err(format!(
                "a manifest line is `<name> <dir> <deps|-> [root] [upstream] [test=<package>] [overloads=<function>,…] [config:<key>=<value>]…`: {line}"
            ));
        };
        let mut is_root = false;
        let mut is_upstreams = false;
        let mut test_of = None;
        let mut overloads = Vec::new();
        let mut config: Option<BTreeMap<String, String>> = None;
        for field in rest {
            if *field == "root" {
                is_root = true;
            } else if *field == "upstream" {
                is_upstreams = true;
            } else if let Some(package) = field.strip_prefix("test=") {
                test_of = Some(package.to_string());
            } else if let Some(functions) = field.strip_prefix("overloads=") {
                overloads = functions.split(',').map(str::to_string).collect();
            } else if let Some((key, value)) = field
                .strip_prefix("config:")
                .and_then(|pair| pair.split_once('='))
            {
                config
                    .get_or_insert_with(BTreeMap::new)
                    .insert(key.to_string(), value.to_string());
            } else {
                return Err(format!("a manifest field is unknown: {field}"));
            }
        }
        entries.push(Entry {
            name: (*name).to_string(),
            dir: (*dir).to_string(),
            deps: if *deps == "-" {
                Vec::new()
            } else {
                deps.split(',').map(str::to_string).collect()
            },
            is_root,
            is_upstreams,
            test_of,
            overloads,
            config,
        });
    }
    Ok(entries)
}

/// The `.ts` files under `dir`, each with its module path (its path in
/// `dir` without the extension), in path order.
fn modules_of(dir: &Path) -> Result<Vec<(ModulePath, String)>, String> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        for entry in std::fs::read_dir(&at).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ts") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
        .into_iter()
        .map(|file| {
            let relative = file
                .strip_prefix(dir)
                .map_err(|error| error.to_string())?
                .with_extension("");
            let module = relative.to_string_lossy().replace('\\', "/");
            let source = std::fs::read_to_string(&file).map_err(|error| error.to_string())?;
            Ok((ModulePath::from(module.as_str()), source))
        })
        .collect()
}

/// The packages of `entries` but the root, each after its dependencies.
fn dependency_order(entries: &[Entry]) -> Result<Vec<&Entry>, String> {
    let mut order: Vec<&Entry> = Vec::new();
    let mut pending: Vec<&Entry> = entries.iter().filter(|entry| !entry.is_root).collect();
    while !pending.is_empty() {
        let before = pending.len();
        let (ready, waiting): (Vec<&Entry>, Vec<&Entry>) = pending.into_iter().partition(|entry| {
            entry
                .deps
                .iter()
                .all(|dep| order.iter().any(|done| &done.name == dep))
        });
        if ready.is_empty() && !waiting.is_empty() {
            return Err("the manifest's dependencies have a cycle or an unknown package".into());
        }
        order.extend(ready);
        pending = waiting;
        if pending.len() == before {
            break;
        }
    }
    Ok(order)
}

/// The names of the packages `entry` depends on through its dependencies,
/// but its own dependencies.
fn transitive(entry: &Entry, entries: &[Entry]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut pending: Vec<&str> = entry.deps.iter().map(String::as_str).collect();
    while let Some(name) = pending.pop() {
        let Some(dep) = entries.iter().find(|candidate| candidate.name == name) else {
            continue;
        };
        for next in &dep.deps {
            if !seen.contains(next) && !entry.deps.contains(next) {
                seen.push(next.clone());
                pending.push(next);
            }
        }
    }
    seen
}

/// Declares each of `functions` of `declaration` as overloaded, by the
/// signatures of the functions `<function>__1`, `<function>__2`, … it
/// declares, which it declares no more: the function's own body stays the
/// one implementation, with its type parameters at run time.
fn declare_overloads(
    declaration: &mut PackageDeclaration,
    functions: &[String],
) -> Result<(), String> {
    for name in functions {
        let mut signatures = (1..)
            .map_while(|position| declaration.values.remove(&format!("{name}__{position}")))
            .map(|value| {
                let mut signatures = value.kind.function_signatures().unwrap_or_default();
                signatures.pop().filter(|_| signatures.is_empty())
            });
        let (Some(Some(first)), Some(rest)) = (
            signatures.next(),
            signatures.collect::<Option<Vec<MethodOverload>>>(),
        ) else {
            return Err(format!("`{name}` has no signatures of one function each"));
        };
        let value = declaration.values.get_mut(name);
        let Some(ValueSymbol {
            mangled_name,
            kind:
                ValueKind::Function {
                    generics,
                    params,
                    ret,
                    type_predicate,
                    overloads,
                    ..
                },
            ..
        }) = value
        else {
            return Err(format!("the package declares no function `{name}`"));
        };
        if let Some(runtime) = declaration.runtime_functions.get_mut(mangled_name)
            && !generics.is_empty()
        {
            runtime.generic_count = generics.len();
        }
        *generics = first.generics;
        *params = first.params;
        *ret = first.ret;
        *type_predicate = first.predicate;
        *overloads = rest;
    }
    Ok(())
}

/// The run of the case at `path`: its packages compiled through our front
/// end `front_end` and the engine, then its script compiled and run with
/// them linked; with, in `differences`, how each package's check (every
/// feature on) differs from upstream's front end's
/// ([`declaration_differences`]).
fn run_case(
    front_end: &dyn FrontEnd,
    path: &Path,
    runtime: &Runtime,
    stdlib: &[PackageDeclaration],
    differences: &mut Vec<String>,
) -> Result<(Run, String), String> {
    let entries = manifest(path)?;
    let root = entries
        .iter()
        .find(|entry| entry.is_root)
        .ok_or("the manifest has no `root` entry")?;
    let scripts = modules_of(&path.join(&root.dir))?;
    let [(script_path, source)] = scripts.as_slice() else {
        return Err("the root entry is one script".to_string());
    };
    let mut compiled: BTreeMap<String, up::CompiledPackage> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for entry in dependency_order(&entries)? {
        let modules = modules_of(&path.join(&entry.dir))?;
        let modules: Vec<(ModulePath, &str)> = modules
            .iter()
            .map(|(module, source)| (module.clone(), source.as_str()))
            .collect();
        let dependencies: Vec<&PackageDeclaration> = entry
            .deps
            .iter()
            .filter_map(|dep| compiled.get(dep).map(|package| &package.declaration))
            .collect();
        let transitive_names = transitive(entry, &entries);
        let transitive: Vec<&PackageDeclaration> = transitive_names
            .iter()
            .filter_map(|dep| compiled.get(dep).map(|package| &package.declaration))
            .collect();
        let options = PackageOptions {
            config: entry.config.clone(),
            for_tests: root.test_of.as_ref() == Some(&entry.name),
        };
        let compiler: &dyn FrontEnd = if entry.is_upstreams {
            &up::EngineFrontEnd
        } else {
            differences.extend(declaration_differences(
                &entry.name,
                &modules,
                stdlib,
                (&dependencies, &transitive),
                &options,
            ));
            front_end
        };
        match compile_package_ours_with(
            compiler,
            &entry.name,
            &modules,
            stdlib,
            (&dependencies, &transitive),
            &options,
        ) {
            Ok(mut package) => {
                declare_overloads(&mut package.declaration, &entry.overloads)?;
                compiled.insert(entry.name.clone(), package);
                order.push(entry.name.clone());
            }
            Err(stopped) => {
                return Ok((stopped, source.clone()));
            }
        }
    }
    let declarations: Vec<&PackageDeclaration> = order
        .iter()
        .filter_map(|name| compiled.get(name).map(|package| &package.declaration))
        .collect();
    let packages: Vec<&up::CompiledPackage> =
        order.iter().filter_map(|name| compiled.get(name)).collect();
    let compiled_script = match &root.test_of {
        Some(owner) => {
            let owner = compiled
                .get(owner)
                .ok_or("the package a test is of is no package of the manifest")?;
            compile_test_ours(front_end, source, script_path, stdlib, owner, &declarations)
        }
        None => compile_ours(front_end, source, "main.ts", stdlib, &declarations),
    };
    let run = run_compiled_linked(compiled_script, &packages, runtime)?;
    Ok((run, source.clone()))
}

/// The cases, in path order: each directory under [`CASES`] that has a
/// manifest.
fn cases() -> Vec<PathBuf> {
    let mut cases = Vec::new();
    let mut pending = vec![PathBuf::from(CASES)];
    while let Some(dir) = pending.pop() {
        if dir.join("packages.manifest").is_file() {
            cases.push(dir);
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            pending.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir()),
            );
        }
    }
    cases.sort();
    cases
}

/// The ledger's name of the case at `path`.
fn name_of(path: &Path) -> String {
    let relative = path.strip_prefix(CASES).unwrap_or(path);
    format!("packages/{}", relative.to_string_lossy())
}

fn check_case(
    path: &Path,
    runtime: &Runtime,
    stdlib: &[PackageDeclaration],
    ledger: &Ledger,
    outcomes: &BTreeMap<String, Outcome>,
) -> Result<(), String> {
    let mut differences = Vec::new();
    let (run, source) = run_case(&FRONT_END, path, runtime, stdlib, &mut differences)?;
    if !differences.is_empty() {
        return Err(differences.join("\n"));
    }
    let name = name_of(path);
    if let Some(outcome) = outcomes.get(&name) {
        return if outcome.is(&run) {
            Ok(())
        } else {
            Err(format!(
                "the outcomes state {outcome:?}, and the run gives {run:?}: a fix changed the case's outcome, so update or remove its line"
            ))
        };
    }
    let upstream = path.starts_with(Path::new(CASES).join("upstream"));
    let stated = if upstream {
        Stated {
            result: Some(NO_RESULT.to_string()),
            ..Stated::default()
        }
    } else {
        let stated = Stated::of(&source);
        if !stated.is_complete() {
            return Err("a case's script states its result or the failure of its run".into());
        }
        stated
    };
    ledger
        .hold(&name, &run, stated.is(&run))
        .map_err(|failure| format!("{failure}; the script states {stated:?}"))
}

#[test]
fn our_packages_compile_link_and_run_as_their_scripts_state() {
    let mut paths = cases();
    assert!(paths.len() >= CASES_AT_LEAST, "the package cases");
    // `PACKAGES_CASE=<substring>` runs the cases whose path holds it.
    if let Ok(filter) = std::env::var("PACKAGES_CASE") {
        paths.retain(|path| path.to_string_lossy().contains(&filter));
    }
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let ledger = Ledger::read();
        let outcomes = match outcomes() {
            Ok(outcomes) => outcomes,
            Err(failure) => return vec![failure],
        };
        paths
            .iter()
            .filter_map(|path| {
                check_case(path, &runtime, &stdlib, &ledger, &outcomes)
                    .err()
                    .map(|failure| format!("--- {}:\n{failure}", path.display()))
            })
            .collect::<Vec<_>>()
    });
    assert!(
        failures.is_empty(),
        "{} of the cases fail:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// Upstream's package fixtures of generic closures (`generics/` at the
/// contract pin), which PRF-001's gate stopped while `generic-closures`
/// was off.
const GENERIC_CLOSURE_CASES: [&str; 2] = [
    "upstream/generics/generic_function_cross_package",
    "upstream/generics/generic_value_through_plain_package",
];

#[test]
fn upstreams_generic_closure_packages_run_through_the_products_front_end() {
    // D-862 (PRF-014): `generic-closures` is on by default, so the
    // product's own front end, `TscFrontEnd` of the crate's default
    // features, compiles each package and script as every feature on does
    // and the run ends with no trap, as upstream's runner passes it; with
    // the feature off, the gate stops the case.
    assert!(Features::BUILT.has(Feature::GenericClosures));
    let failures = on_big_stack(|| {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for case in GENERIC_CLOSURE_CASES {
            let path = Path::new(CASES).join(case);
            let mut differences = Vec::new();
            let off = FeaturedFrontEnd(Features::BUILT.without(Feature::GenericClosures));
            for (front_end, gated) in [(&TscFrontEnd as &dyn FrontEnd, false), (&off, true)] {
                let ran = run_case(front_end, &path, &runtime, &stdlib, &mut differences);
                let passed = match &ran {
                    Ok((Run::Ran(output), _)) => {
                        !gated && output.outcome.as_ref().is_ok_and(Option::is_none)
                    }
                    Ok((Run::Refused(messages), _)) => {
                        gated && messages.contains("Generic function expressions")
                    }
                    _ => false,
                };
                if !passed {
                    failures.push(format!("{case} (gated: {gated}): {ran:?}"));
                }
            }
            // The packages' check with every feature on, as `check_case`
            // holds every case to: no difference from upstream's front end.
            if !differences.is_empty() {
                failures.push(format!("{case}: {}", differences.join("\n")));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_ledger_lists_cases_that_exist() {
    let names: Vec<String> = cases().iter().map(|path| name_of(path)).collect();
    let ledger = Ledger::read();
    let unknown: Vec<&str> = ledger
        .tests()
        .filter(|test| test.starts_with("packages/") && !names.iter().any(|name| name == test))
        .collect();
    assert!(unknown.is_empty(), "the ledger lists no case {unknown:?}");
}

#[test]
fn the_outcomes_list_upstream_cases_that_exist_and_none_in_the_ledger() {
    let names: Vec<String> = cases().iter().map(|path| name_of(path)).collect();
    let outcomes = outcomes().unwrap_or_else(|failure| panic!("{failure}"));
    let ledger = Ledger::read();
    let wrong: Vec<&String> = outcomes
        .keys()
        .filter(|case| {
            !case.starts_with("packages/upstream/")
                || !names.contains(case)
                || ledger.tests().any(|test| test == case.as_str())
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "the outcomes list only upstream's cases, each once, none in the ledger: {wrong:?}"
    );
}

/// How our check of the package `name` differs from upstream's front end's
/// on the same request (`EngineFrontEnd`), where both check it with no
/// error: its declaration, and its tree's `exports`, `internal_modules`
/// and `package_root_module`, the parts of a package's tree its consumers
/// and the engine's linking read.
fn declaration_differences(
    name: &str,
    modules: &[(ModulePath, &str)],
    stdlib: &[PackageDeclaration],
    declarations: (&[&PackageDeclaration], &[&PackageDeclaration]),
    options: &PackageOptions,
) -> Vec<String> {
    let upstream = check_package_with_options(
        &up::EngineFrontEnd,
        name,
        modules,
        stdlib,
        declarations,
        options,
    );
    let Ok(upstream) = upstream else {
        return Vec::new();
    };
    if upstream
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Vec::new();
    }
    let ours = match check_package_with_options(
        &FRONT_END,
        name,
        modules,
        stdlib,
        declarations,
        options,
    ) {
        Ok(ours) => ours,
        // The case's run reports it, through `compile_package_ours_with`.
        Err(_) => return Vec::new(),
    };
    // A check with an error publishes nothing to compare: the case's run
    // reports it.
    if ours
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Vec::new();
    }
    // Upstream's front end lists no static a class inherits as its own
    // (INT-135, D-756: a consumer reads a package's subclass's copies, own
    // properties and inherited statics through them): ours is compared
    // without them, and tested on its own (`tests/lowering_packages.rs`,
    // the cases under `packages/modules/`).
    let mut ours = ours;
    without_listed_statics(&mut ours);
    without_evaluations(&mut ours);
    without_dropped_re_exports(&mut ours, &upstream, name);
    without_shared_names(&mut ours, name);
    let mut differences = Vec::new();
    let mut compare = |part: &str, ours: String, theirs: String| {
        if ours != theirs {
            differences.push(format!(
                "{name}: the {part} differs from upstream's:\n--- ours\n{ours}\n--- upstream's\n{theirs}"
            ));
        }
    };
    // The shapes apart: ours may hold more (a shape of an alias's body
    // that our label writes out, D-717), never fewer.
    // Upstream's front end writes no `type_only` (CD-039 is the
    // contract's and its renderer's, not its front end's; CD-103): ours is compared
    // without it, and tested on its own (`tests/lowering_packages.rs`,
    // D-751).
    let mut our_declaration = ours.declaration.clone();
    for symbol in our_declaration.types.values_mut() {
        symbol.type_only = false;
    }
    for symbol in our_declaration.values.values_mut() {
        symbol.type_only = false;
    }
    let (our_declaration, our_shapes) = without_shapes(&our_declaration, name, true);
    let (their_declaration, their_shapes) = without_shapes(&upstream.declaration, name, false);
    compare("declaration", our_declaration, their_declaration);
    let missing: Vec<String> = their_shapes
        .into_iter()
        .filter(|shape| !our_shapes.contains(shape))
        .collect();
    compare("shapes upstream's has", String::new(), missing.join("\n"));
    // In any order: the contract's `exports` is one entry per export, read
    // by name (ours in the source's order, upstream's in its inference
    // passes', D-717). Upstream's front end gives a type's entry at each
    // name it is exported under, ours once (D-751; codegen reads no type's
    // entry and the rest read them as a set): upstream's repeated entry
    // (the same name, target and kind) is read once, at its first span,
    // and ours has none. Upstream's target of a value's second name is its
    // first name, where ours is the value (INT-214): the first's target is
    // read for it.
    let entries = |checked: &CheckedPackage, ours: bool| {
        let mut entries = checked.typed_ast.exports.clone();
        let targets: BTreeMap<_, _> = entries
            .iter()
            .filter(|entry| entry.kind != ExportKind::Type)
            .map(|entry| (entry.public_name.clone(), entry.target.clone()))
            .collect();
        for entry in &mut entries {
            if entry.kind != ExportKind::Type
                && let Some(target) = targets.get(&entry.target)
            {
                entry.target = target.clone();
            }
        }
        entries.sort_by(|a, b| {
            (
                a.public_name.as_str(),
                format!("{:?}", a.kind),
                a.span.start,
            )
                .cmp(&(
                    b.public_name.as_str(),
                    format!("{:?}", b.kind),
                    b.span.start,
                ))
        });
        let before = entries.len();
        entries.dedup_by(|later, earlier| {
            later.public_name == earlier.public_name
                && later.target == earlier.target
                && later.kind == earlier.kind
        });
        if ours && entries.len() != before {
            return format!("{:#?}\n(ours repeats an entry)", checked.typed_ast.exports);
        }
        format!("{entries:#?}")
    };
    compare("exports", entries(&ours, true), entries(&upstream, false));
    // Each module's surface (`InternalModuleExports` is not serializable).
    // Of a package with overrides, the `config` module's spans are the
    // author's text, as upstream's (D-754 (6)).
    let internal = |checked: &CheckedPackage, ours: bool| {
        let modules: Vec<_> = checked
            .typed_ast
            .internal_modules
            .iter()
            .map(|(path, module)| {
                (
                    path.as_str().to_string(),
                    &module.values,
                    &module.types,
                    &module.unexported,
                )
            })
            .collect();
        normalized(&modules, name, ours)
    };
    compare(
        "internal modules",
        internal(&ours, true),
        internal(&upstream, false),
    );
    compare(
        "root module",
        format!("{:?}", ours.typed_ast.package_root_module),
        format!("{:?}", upstream.typed_ast.package_root_module),
    );
    differences
}

/// Our check `checked` without the statics its classes list as their own
/// though they inherit them (D-756): each export entry that names a
/// class's static by another function or global (an inherited static's,
/// a copy's), or a copy's or an own property's function (`#<copy>`,
/// `#<own>`), and the class's static it is the entry of.
fn without_listed_statics(checked: &mut CheckedPackage) {
    fn is_listed(public: &str, target: &str) -> bool {
        (public != target && public.contains("#static#"))
            || target.contains("#<copy>")
            || target.contains("#<own>")
    }
    let listed: std::collections::BTreeSet<String> = checked
        .typed_ast
        .exports
        .iter()
        .filter(|entry| is_listed(entry.public_name.as_str(), entry.target.as_str()))
        .map(|entry| entry.public_name.as_str().to_string())
        .collect();
    checked
        .typed_ast
        .exports
        .retain(|entry| !listed.contains(entry.public_name.as_str()));
    let strip = |symbol: &mut submilli_front_end::TypeSymbol| {
        let class = symbol.mangled_name.as_str().to_string();
        let submilli_front_end::TypeKind::Class {
            statics,
            static_visibility,
            static_fields,
            static_accessors,
            ..
        } = &mut symbol.kind
        else {
            return;
        };
        let named = |name: &str| listed.contains(&format!("{class}#static#{name}"));
        statics.retain(|name, _| !named(name));
        static_visibility.retain(|name, _| !named(name));
        static_fields.retain(|name, _| !named(name));
        static_accessors.retain(|half| {
            !listed.contains(half.function.as_str())
                && !half.function.as_str().contains("#<copy>")
                && !half.function.as_str().contains("#<own>")
        });
    };
    for symbol in checked.declaration.types.values_mut() {
        strip(symbol);
    }
    for module in checked.typed_ast.internal_modules.values_mut() {
        for symbol in module.types.values_mut() {
            strip(symbol);
        }
    }
}

/// Our check `checked` without the function in the surface of each module
/// the package's load does not evaluate, which a test's import of the module
/// calls (INT-151, D-1128). Upstream's front end evaluates every module when
/// the package is loaded, and has none.
fn without_evaluations(checked: &mut CheckedPackage) {
    for module in checked.typed_ast.internal_modules.values_mut() {
        module
            .values
            .retain(|_, value| !value.mangled_name.as_str().ends_with("#<evaluate>"));
    }
}

/// Our check `ours` of the package `package` without each name it re-exports
/// from another package (CD-041) that `upstream`'s declaration, or its
/// module's surface, lacks: upstream's front end drops such a re-export
/// (I-055). Ours is tested on its own (`submilli-tsc`'s
/// `tests/lowering_package_modules.rs`, the cases under
/// `packages/modules/`).
fn without_dropped_re_exports(ours: &mut CheckedPackage, upstream: &CheckedPackage, package: &str) {
    let is_own = |mangled: &submilli_front_end::MangledName| {
        submilli_front_end::mangle::package_of(mangled).as_deref() == Some(package)
    };
    let declaration = &upstream.declaration;
    ours.declaration
        .values
        .retain(|name, value| is_own(&value.mangled_name) || declaration.values.contains_key(name));
    ours.declaration
        .types
        .retain(|name, ty| is_own(&ty.mangled_name) || declaration.types.contains_key(name));
    for (path, module) in &mut ours.typed_ast.internal_modules {
        let theirs = upstream.typed_ast.internal_modules.get(path);
        module.values.retain(|name, value| {
            is_own(&value.mangled_name)
                || theirs.is_some_and(|theirs| theirs.values.contains_key(name))
        });
        module.types.retain(|name, ty| {
            is_own(&ty.mangled_name) || theirs.is_some_and(|theirs| theirs.types.contains_key(name))
        });
    }
}

/// Our check `ours` of the package `package` as upstream's front end writes
/// what ours gives another form (INT-214): a value of two names has its
/// first name's mangled name at both (D-1790), where upstream's has each
/// name's own; and the function of the package that calls another package's
/// under a name the runtime calls (`#<entry>#`, D-1792), which upstream's
/// has not, is no export.
fn without_shared_names(ours: &mut CheckedPackage, package: &str) {
    ours.typed_ast
        .exports
        .retain(|entry| !entry.target.as_str().contains("#<entry>#"));
    let own: std::collections::BTreeSet<_> = ours
        .typed_ast
        .exports
        .iter()
        .filter(|entry| entry.kind != ExportKind::Type)
        .map(|entry| &entry.public_name)
        .collect();
    for (name, value) in &mut ours.declaration.values {
        let mangled = submilli_front_end::mangle::package_symbol(package, name);
        if own.contains(&mangled) && own.contains(&value.mangled_name) {
            value.mangled_name = mangled;
        }
    }
}

/// The declaration `declaration` [`normalized`] without its `shapes`, and
/// the shapes, each [`normalized`].
fn without_shapes(
    declaration: &PackageDeclaration,
    package: &str,
    ours: bool,
) -> (String, Vec<String>) {
    let mut bare = declaration.clone();
    let shapes = std::mem::take(&mut bare.shapes);
    let shapes = shapes
        .iter()
        .map(|shape| normalized(shape, package, ours))
        .collect();
    (normalized(&bare, package, ours), shapes)
}

/// `value` as JSON, written as the same type whichever of two spellings
/// each side gives (D-717): an alias's label of a primitive as the
/// primitive (the checker keeps no alias of a primitive, D-200, where
/// upstream's front end labels it); a label of an alias of the package
/// `package` over its body as the alias's reference (upstream's front end
/// refers to an alias of a recursive cycle by name where the lowering
/// writes the label once, D-492's walk; the body is the alias's entry in
/// `runtime_types` either way); of `ours`, a type parameter renamed apart
/// (`T_1`, the lowering's, D-712) by its written name. And three pairs of
/// one TypeScript type each (I-622, D-757): an interface's optional method
/// (ours, of no type parameter) as the optional property of its function
/// type (upstream's); a label of a built-in alias (`Pick<P, "a">`,
/// upstream's) as its body (ours); and a label of an alias of the
/// package, of no type argument, whose body is a template literal type
/// (upstream's) as that body (ours).
fn normalized(value: &impl serde::Serialize, package: &str, ours: bool) -> String {
    fn of_package(mangled: &str, package: &str) -> bool {
        let own = |rest: &str| {
            rest.strip_prefix(package)
                .is_some_and(|rest| rest.starts_with('#'))
        };
        own(mangled) || mangled.strip_prefix("mod:").is_some_and(own)
    }
    fn written(name: &str) -> String {
        match name.rsplit_once('_') {
            Some((written, suffix))
                if !written.is_empty()
                    && !suffix.is_empty()
                    && suffix.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                written.to_string()
            }
            _ => name.to_string(),
        }
    }
    /// The bodies of the aliases of no type parameter in `value` whose
    /// body is a template literal type, by mangled name.
    fn template_aliases(
        value: &serde_json::Value,
        found: &mut std::collections::BTreeMap<String, serde_json::Value>,
    ) {
        match value {
            serde_json::Value::Object(map) => {
                if let (Some(serde_json::Value::String(mangled)), Some(kind)) =
                    (map.get("mangled_name"), map.get("kind"))
                    && let Some(alias) = kind.get("Alias")
                    && alias
                        .get("generics")
                        .and_then(|generics| generics.get("names"))
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(Vec::is_empty)
                    && let Some(body) = alias.get("ty")
                    && body.get("TemplateLiteral").is_some()
                {
                    found.insert(mangled.clone(), body.clone());
                }
                for field in map.values() {
                    template_aliases(field, found);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    template_aliases(item, found);
                }
            }
            _ => {}
        }
    }
    /// Of ours, an interface's optional methods of no type parameter, each
    /// moved to the interface's properties as an optional property of its
    /// function type, as upstream's front end writes one.
    fn optional_methods_as_properties(interface: &mut serde_json::Map<String, serde_json::Value>) {
        let Some(serde_json::Value::Object(methods)) = interface.get_mut("methods") else {
            return;
        };
        let optional: Vec<String> = methods
            .iter()
            .filter(|(_, method)| {
                method.get("optional") == Some(&serde_json::Value::Bool(true))
                    && method
                        .get("generics")
                        .and_then(|generics| generics.get("names"))
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(Vec::is_empty)
            })
            .map(|(name, _)| name.clone())
            .collect();
        let mut moved = Vec::new();
        for name in optional {
            let Some(method) = methods.remove(&name) else {
                continue;
            };
            let params: Vec<serde_json::Value> = method
                .get("params")
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            let flag = |param: &serde_json::Value, key: &str| {
                param.get(key) == Some(&serde_json::Value::Bool(true))
            };
            let omitted = params
                .iter()
                .filter(|param| {
                    flag(param, "optional")
                        || param
                            .get("default")
                            .is_some_and(|default| !default.is_null())
                })
                .count();
            let function = serde_json::json!({
                "Function": {
                    "has_rest": params.iter().any(|param| flag(param, "rest")),
                    "optional": omitted,
                    "params": params
                        .iter()
                        .map(|param| param.get("ty").cloned().unwrap_or(serde_json::Value::Null))
                        .collect::<Vec<_>>(),
                    "predicate": method.get("predicate").cloned().unwrap_or(serde_json::Value::Null),
                    "ret": method.get("ret").cloned().unwrap_or(serde_json::Value::Null),
                }
            });
            moved.push((
                name,
                serde_json::json!({
                    "doc": method.get("doc").cloned().unwrap_or(serde_json::Value::Null),
                    "intrinsic": false,
                    "optional": true,
                    "readonly": false,
                    "ty": function,
                }),
            ));
        }
        if let Some(serde_json::Value::Object(properties)) = interface.get_mut("properties") {
            properties.extend(moved);
        }
    }
    fn unlabel(
        value: &mut serde_json::Value,
        package: &str,
        ours: bool,
        aliases: &std::collections::BTreeMap<String, serde_json::Value>,
    ) {
        match value {
            serde_json::Value::Object(map) => {
                for field in map.values_mut() {
                    unlabel(field, package, ours, aliases);
                }
                if ours && let Some(serde_json::Value::Object(interface)) = map.get_mut("Interface")
                {
                    optional_methods_as_properties(interface);
                }
                if ours {
                    if let Some(serde_json::Value::String(name)) = map.get_mut("TypeVar") {
                        *name = written(name);
                    }
                    if let Some(serde_json::Value::Array(names)) = map.get_mut("names") {
                        for name in names.iter_mut() {
                            if let serde_json::Value::String(text) = name {
                                *text = written(text);
                            }
                        }
                    }
                }
                if map.len() == 1
                    && let Some(serde_json::Value::Object(alias)) = map.get("Alias")
                {
                    if let Some(primitive @ serde_json::Value::String(_)) = alias.get("ty") {
                        *value = primitive.clone();
                    } else if let Some(serde_json::Value::String(mangled)) = alias.get("mangled")
                        && mangled.starts_with("submilli:")
                        && let Some(body) = alias.get("ty")
                    {
                        *value = body.clone();
                    } else if let Some(serde_json::Value::String(mangled)) = alias.get("mangled")
                        && let Some(body) = aliases.get(mangled)
                        && alias
                            .get("args")
                            .and_then(serde_json::Value::as_array)
                            .is_some_and(Vec::is_empty)
                    {
                        *value = body.clone();
                    } else if let Some(serde_json::Value::String(mangled)) = alias.get("mangled")
                        && of_package(mangled, package)
                    {
                        let mut reference = alias.clone();
                        reference.remove("ty");
                        let mut wrapped = serde_json::Map::new();
                        wrapped
                            .insert("AliasRef".to_string(), serde_json::Value::Object(reference));
                        *value = serde_json::Value::Object(wrapped);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items.iter_mut() {
                    unlabel(item, package, ours, aliases);
                }
            }
            _ => {}
        }
    }
    let mut json = serde_json::to_value(value).unwrap_or(serde_json::Value::Null);
    let mut aliases = std::collections::BTreeMap::new();
    template_aliases(&json, &mut aliases);
    unlabel(&mut json, package, ours, &aliases);
    serde_json::to_string_pretty(&json).unwrap_or_default()
}

/// The engine's compile for its tests of the package `name` of `modules`.
fn compiled_for_tests(name: &str, modules: &[(&str, &str)]) -> up::CompiledPackage {
    let modules: Vec<(ModulePath, &str)> = modules
        .iter()
        .map(|(path, text)| (ModulePath::from(*path), *text))
        .collect();
    compile_package_ours_with(
        &TscFrontEnd,
        name,
        &modules,
        &stdlib(),
        (&[], &[]),
        &PackageOptions {
            for_tests: true,
            ..PackageOptions::default()
        },
    )
    .unwrap_or_else(|run| panic!("{name}: {run:?}"))
}

#[test]
fn the_engines_warnings_of_a_module_a_test_evaluates_do_not_name_its_evaluation() {
    // INT-151 (D-1128, I-1226): the module's statements are the body of a
    // function the author did not write.
    let compiled = compiled_for_tests(
        "@t/checks",
        &[
            ("lib", "/** One. */\nexport const x: number = 1;\n"),
            (
                "m",
                "import { check } from \"submilli:security\";\nexport const q: number = 7;\ncheck(\"fs.read\", { path: \"a\" });\n",
            ),
        ],
    );
    let warnings: Vec<(&str, Vec<&str>)> = compiled
        .warnings
        .iter()
        .map(|warning| {
            let help = warning.help.iter().map(String::as_str).collect();
            (warning.message.as_str(), help)
        })
        .collect();
    assert_eq!(
        warnings,
        [(
            "`check()` is called in a function value that no exported function or exported constant names",
            vec!["Call `check()` directly in the body of an exported function"]
        )]
    );
}

#[test]
fn many_modules_a_test_evaluates_are_within_the_engines_limits() {
    // INT-151: the engine's authority analysis holds 262,144 effects, and
    // copies those of a function to each that calls it by name. Each module
    // here has ones of its own at its top level, and the evaluations call
    // each other through a local.
    let modules: Vec<(String, String)> = (0..1_500_usize)
        .map(|index| {
            let imports: String = (index.saturating_sub(5)..index)
                .map(|before| format!("import \"./m{before}\";\n"))
                .collect::<Vec<_>>()
                .concat();
            let source = format!(
                "{imports}console.log(\"a\");\nconsole.log(\"b\");\nexport const v: number = {index};\n"
            );
            (format!("m{index}"), source)
        })
        .chain([(
            "lib".to_string(),
            "/** One. */\nexport const x: number = 1;\n".to_string(),
        )])
        .collect();
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(path, source)| (path.as_str(), source.as_str()))
        .collect();
    assert_eq!(compiled_for_tests("@t/chain", &modules).warnings, []);
}
