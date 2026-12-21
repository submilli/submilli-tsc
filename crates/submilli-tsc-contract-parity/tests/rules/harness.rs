//! The shim the ported rule tests compile through (INT-008, D-225): the
//! names of upstream's `typechecker::rules::test_util` and of the engine's
//! entry points those tests call, each compiling its source through both
//! front ends. On each tree the engine runs what it runs on whatever tree a
//! front end returns: Submilli's rules (`check_script_submilli`,
//! `check_package_submilli`), and for a package that compiles, capability
//! derivation and authority analysis. What they give on our tree must be
//! what they give on the engine's own front end's, or the call fails
//! naming the difference; it returns our result, which upstream's
//! assertions then hold too.
//!
//! What the engine's rules give is read from the engine's own entry points
//! (`check_parsed_script`, `compile_package_request`), which report a
//! front end's diagnostics first and the engine's after them: the engine's
//! part is what follows the front end's own check. TypeScript's rules are
//! not compared: on our tree they are the pin's (row `missing-return` and
//! the others of §13), on the engine's its own copies.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::compiler_error::CompileError;
use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageRequest, PackageSurface,
    ScriptRequest, Severity, TypedAst,
};
use submilli_tsc::TscFrontEnd;
use submilli_tsc_contract_parity::up;
use up::compile::PackageSourceModule;

use super::common::on_big_stack;

thread_local! {
    /// The engine's front end's declaration of each package a test built,
    /// by name: a test passes on the declaration `run_package` gave it, ours,
    /// and the engine's side compiles against its own (a test thread's own
    /// table, as each test builds its own packages).
    static ENGINES_DECLARATIONS: RefCell<BTreeMap<String, PackageDeclaration>> =
        const { RefCell::new(BTreeMap::new()) };
}

/// The engine's side of `declarations`: the engine's front end's
/// declaration of each package a test built, and any other (one a test
/// wrote) as it is.
fn engines_side(declarations: &[&PackageDeclaration]) -> Vec<PackageDeclaration> {
    ENGINES_DECLARATIONS.with(|built| {
        let built = built.borrow();
        declarations
            .iter()
            .map(|declaration| {
                built
                    .get(&declaration.package_name)
                    .cloned()
                    .unwrap_or_else(|| (*declaration).clone())
            })
            .collect()
    })
}

fn note_engines(declaration: PackageDeclaration) {
    ENGINES_DECLARATIONS.with(|built| {
        built
            .borrow_mut()
            .insert(declaration.package_name.clone(), declaration);
    });
}

/// The engine's core standard library, which its package entry points
/// compile against.
fn core_stdlib() -> Vec<PackageDeclaration> {
    up::Stdlib::core().package_declarations()
}

/// Every diagnostic of a compile's end: its diagnostics, and a fatal
/// failure as one more.
fn all_of(result: &Result<Vec<Diagnostic>, CompileError>, file: FileId) -> Vec<Diagnostic> {
    match result {
        Ok(warnings) => warnings.clone(),
        Err(error) => error.clone().into_diagnostics(file),
    }
}

/// What follows `front_end`'s diagnostics in `all`: the engine's part. A
/// compile whose diagnostics do not start with the front end's (a fatal
/// failure before the rules) is all the engine's.
fn engines_part(front_end: &[Diagnostic], all: &[Diagnostic]) -> Vec<Diagnostic> {
    match all.strip_prefix(front_end) {
        Some(rest) => rest.to_vec(),
        None => all.to_vec(),
    }
}

fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

thread_local! {
    /// The recorded cause of the difference the next comparison is to
    /// find (`expect_difference`).
    static EXPECTED_DIFFERENCE: RefCell<Option<Cause>> = const { RefCell::new(None) };
}

/// A part of what the engine gives on a tree, which the comparison holds
/// each to the other front end's (D-763).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The engine's rules' diagnostics.
    Rules,
    /// Whether the package compiles.
    Compiles,
    /// The required capabilities.
    Capabilities,
    /// The authority map.
    Authority,
}

/// The recorded cause of a difference, and the parts it changes: a
/// difference in another part fails the comparison, as one with no cause
/// does.
#[derive(Clone, Copy, Debug)]
pub struct Cause {
    pub text: &'static str,
    pub parts: &'static [Part],
}

/// The next comparison of this test is to find a difference, for the
/// recorded `cause` (a TypeScript rule of ours, a narrowing or a type the
/// pin decides otherwise than the engine's front end; D-763): it passes
/// with our result, which the test's own assertions then state, and fails
/// if the two agree, so that a cause that is gone is no longer recorded,
/// or if they differ in a part the cause does not change.
pub fn expect_difference(cause: Cause) {
    EXPECTED_DIFFERENCE.with(|expected| *expected.borrow_mut() = Some(cause));
}

/// TypeScript rejects the source, where the engine's front end accepts it
/// (`'x' is of type 'unknown'.`, TS18046): our check's errors, beside
/// which the engine's rules report what they find in the tree we keep.
pub const TYPESCRIPT_REJECTS: Cause = Cause {
    text: "TypeScript rejects the source (TS18046)",
    parts: &[Part::Rules, Part::Compiles],
};

/// Row `path-narrowing-across-calls` (O-136, D-962) ends a property path's
/// narrowing at a call or at a write through another reference, where the
/// engine's front end keeps it: our check's error at a read that needed
/// it (TypeScript's, at the path's declared type), beside which the
/// engine's rules report what they find in the tree we keep.
pub const PATH_NARROWING_ENDS: Cause = Cause {
    text: "row `path-narrowing-across-calls` (O-136)",
    parts: &[Part::Rules, Part::Compiles],
};

/// An optional chain is our tree's held parts (D-403), where the engine's
/// front end writes an `OptionalChain`: the engine's rules name what a
/// held part reads, an optional call is a call of a held value, and the
/// authority analysis gives a chain's interface property no "interface
/// property may invoke an accessor" effect, which it gives the chain part
/// (I-665).
pub const HELD_CHAIN: Cause = Cause {
    text: "an optional chain's held parts (D-403)",
    parts: &[Part::Rules, Part::Authority],
};

/// A built-in our tree constructs through the constructor interface the
/// prelude declares for it (`new TextEncoder()`, a `MethodCall` of its
/// construct signature), where the engine's front end calls the class's
/// constructor: the engine's authority analysis notes that call as an
/// unresolved one, and ours as a call of a runtime's value.
pub const BUILT_IN_CONSTRUCTED: Cause = Cause {
    text: "a built-in constructed through its constructor interface",
    parts: &[Part::Authority],
};

/// A type our tree names as the package declares it (`AliasRef`), where
/// the engine's front end writes the alias with its body (`Alias`): the
/// engine's authority analysis reads a member of an `AliasRef` as no
/// structural property (I-662).
pub const ALIAS_REFERENCE: Cause = Cause {
    text: "an alias named by `AliasRef`",
    parts: &[Part::Authority],
};

/// TypeScript's narrowing, which the pin's checker gives our tree, decides
/// otherwise than the engine's front end's (what a `switch` leaves
/// unmatched).
pub const TYPESCRIPT_NARROWS: Cause = Cause {
    text: "TypeScript's narrowing",
    parts: &[Part::Rules],
};

/// An expression our tree types as TypeScript does, a literal of its
/// literal type (`1`), where the engine's front end widens it (`number`).
pub const LITERAL_TYPE: Cause = Cause {
    text: "a literal of its literal type",
    parts: &[Part::Rules],
};

/// A class a package exports by `export type`, which TypeScript exports
/// as a type alone (our declaration's `type_only`), where the engine's
/// front end exports its value too: its constructor and statics are
/// public there.
pub const TYPE_ONLY_EXPORT: Cause = Cause {
    text: "a class exported by `export type`",
    parts: &[Part::Authority],
};

/// A static field a subclass inherits, which our tree writes as the
/// subclass's own accessors (`Sub.get f`, `Sub.set f`: JavaScript's own
/// property of the subclass once written through it, INT-067, D-428):
/// the analysis lists them as public callables of no effect, which the
/// engine's front end does not write.
pub const SUBCLASS_STATIC_ACCESSORS: Cause = Cause {
    text: "a subclass's accessors of an inherited static field",
    parts: &[Part::Authority],
};

/// Ends a comparison that found `differences`, each in its part: each
/// must be in a part the recorded cause changes, and a recorded cause
/// must find one.
fn settle(differences: Vec<(Part, String)>) {
    let expected = EXPECTED_DIFFERENCE.with(|expected| expected.borrow_mut().take());
    let unexplained: Vec<&str> = differences
        .iter()
        .filter(|(part, _)| !expected.is_some_and(|cause| cause.parts.contains(part)))
        .map(|(_, difference)| difference.as_str())
        .collect();
    if !unexplained.is_empty() {
        let recorded = expected.map_or("none", |cause| cause.text);
        panic!(
            "(the recorded cause: {recorded})\n{}",
            unexplained.join("\n")
        );
    }
    if let (true, Some(cause)) = (differences.is_empty(), expected) {
        panic!(
            "the difference recorded for this test ({}) is gone: both agree",
            cause.text
        );
    }
}

/// A diagnostic as the comparison sees it (D-763): its severity, message,
/// help and notes, and the line its span starts on. A column is each
/// front end's tree's: ours spans TypeScript's nodes (a declaration with
/// its `export`, an expression statement without its `;`, an optional
/// chain by its held parts, D-403), the engine's front end its own.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Seen {
    /// The file of its span: a curated package's module; a script's one
    /// file is 0.
    file: u32,
    line: usize,
    severity: String,
    message: String,
    help: Vec<String>,
    notes: Vec<(usize, String)>,
}

/// The 1-based line of `span` in `texts`, the sources by file; 0 for a
/// span of no file of theirs.
fn line_of(span: &submilli_front_end::Span, texts: &[&str]) -> usize {
    texts
        .get(span.file.0 as usize)
        .and_then(|text| text.get(..span.start as usize))
        .map_or(0, |before| before.matches('\n').count() + 1)
}

/// `diagnostics` as the comparison sees them, in order of their lines: the
/// engine's rules report in the order of a tree's lists (`exports` first),
/// which is each front end's own.
fn seen(diagnostics: &[Diagnostic], texts: &[&str]) -> Vec<Seen> {
    let mut seen: Vec<Seen> = diagnostics
        .iter()
        .map(|diagnostic| Seen {
            file: diagnostic.span.file.0,
            line: line_of(&diagnostic.span, texts),
            severity: format!("{:?}", diagnostic.severity),
            message: diagnostic.message.clone(),
            help: diagnostic.help.clone(),
            notes: diagnostic
                .notes
                .iter()
                .map(|(span, note)| (line_of(span, texts), note.clone()))
                .collect(),
        })
        .collect();
    seen.sort();
    seen
}

/// An effect as the comparison sees it: all but its sink's span.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EffectSeen {
    capability: Option<String>,
    known_bindings: BTreeMap<String, String>,
    unresolved: bool,
    reason: Option<String>,
}

fn effects_seen(effects: &[up::authority::AuthorityEffect]) -> BTreeSet<EffectSeen> {
    effects
        .iter()
        .map(|effect| EffectSeen {
            capability: effect.capability.clone(),
            known_bindings: effect.known_bindings.clone(),
            unresolved: effect.unresolved,
            reason: effect.reason.clone(),
        })
        .collect()
}

/// A callable as the comparison sees it, named by its kind and name (its
/// id holds its span).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CallableSeen {
    kind: String,
    name: String,
    exposure: String,
    checks: BTreeSet<Option<String>>,
    direct_effects: BTreeSet<EffectSeen>,
    transitive_effects: BTreeSet<EffectSeen>,
}

/// An authority map as the comparison sees it (D-763): each callable by
/// its kind, name and exposure, with the capabilities of its checks and
/// its effects; each edge by the callables it joins; each route by its
/// callable and effects. Spans are left out (`Seen`), and so is how many
/// sinks give one effect: the engine's front end writes a narrowed path
/// as reads at each statement it narrows (`if (input.kind === "a")
/// return;` reads `input.kind` at the `if` and at the `return`), ours as
/// the reads the program makes.
#[derive(Debug, PartialEq, Eq)]
struct AuthoritySeen {
    callables: BTreeSet<CallableSeen>,
    edges: BTreeSet<(String, Option<String>, bool, Option<String>)>,
    routes: BTreeSet<(String, BTreeSet<EffectSeen>)>,
}

fn authority_seen(map: &up::authority::AuthorityMap, ours: &BTreeSet<String>) -> AuthoritySeen {
    let names: BTreeMap<&str, String> = map
        .callables
        .iter()
        .map(|callable| {
            (
                callable.id.as_str(),
                format!("{:?} {}", callable.kind, callable.name),
            )
        })
        .collect();
    let name_of = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_string());
    // The adapter of a virtual package's function (D-764) that no edge
    // reaches and our tree has not (`ours`, by name): the engine's front
    // end lowers the callee of each call of one as a value first, and keeps
    // the adapter it builds there. An adapter of ours is compared.
    let reached: BTreeSet<&str> = map
        .edges
        .iter()
        .filter_map(|edge| edge.target.as_deref())
        .collect();
    let dropped = |id: &str| {
        id.contains("tool:value:")
            && !reached.contains(id)
            && !names.get(id).is_some_and(|name| ours.contains(name))
    };
    AuthoritySeen {
        callables: map
            .callables
            .iter()
            .filter(|callable| !dropped(&callable.id))
            .map(|callable| CallableSeen {
                kind: format!("{:?}", callable.kind),
                name: callable.name.clone(),
                exposure: format!("{:?}", callable.exposure),
                checks: callable
                    .checks
                    .iter()
                    .map(|check| check.capability.clone())
                    .collect(),
                direct_effects: effects_seen(&callable.direct_effects),
                transitive_effects: effects_seen(&callable.transitive_effects),
            })
            .collect(),
        edges: map
            .edges
            .iter()
            .filter(|edge| !dropped(&edge.caller))
            .map(|edge| {
                (
                    name_of(&edge.caller),
                    edge.target.as_deref().map(name_of),
                    edge.unresolved,
                    edge.reason.clone(),
                )
            })
            .collect(),
        routes: map
            .routes
            .iter()
            .filter(|route| !dropped(&route.callable))
            .map(|route| {
                let effects: Vec<up::authority::AuthorityEffect> = route
                    .effects
                    .iter()
                    .map(|effect| effect.effect.clone())
                    .collect();
                (name_of(&route.callable), effects_seen(&effects))
            })
            .collect(),
    }
}

/// The adapters of virtual packages' functions (D-764) of `map`, by name.
fn adapters_of(map: &up::authority::AuthorityMap) -> BTreeSet<String> {
    map.callables
        .iter()
        .filter(|callable| callable.id.contains("tool:value:"))
        .map(|callable| format!("{:?} {}", callable.kind, callable.name))
        .collect()
}

/// The required capabilities as a set: the engine derives one for each call
/// node of the tree's arena, and its front end leaves a node it built and
/// dropped there (a virtual call for the callee's name alone, beside the
/// call's), so the same requirement may come more than once (D-763).
fn capabilities_seen(capabilities: &[up::DerivedCapability]) -> BTreeSet<String> {
    capabilities
        .iter()
        .map(|capability| format!("{capability:?}"))
        .collect()
}

/// A script through one front end: its check, and the engine's check of it
/// (the front end's diagnostics, then Submilli's rules).
struct ScriptRun {
    checked: Result<submilli_front_end::CheckedScript, CompileError>,
    engines: Vec<Diagnostic>,
    all: Vec<Diagnostic>,
}

fn script_through(
    front_end: &(dyn FrontEnd + Sync),
    source: &str,
    dependencies: &[PackageDeclaration],
) -> ScriptRun {
    let source = source.to_string();
    let dependencies = dependencies.to_vec();
    on_big_stack(move || {
        let stdlib = up::runtime::stdlib_package_declarations();
        let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
        let dependencies: Vec<&PackageDeclaration> = dependencies.iter().collect();
        let request = ScriptRequest {
            dependencies: &dependencies,
            ..up::script_request(&stdlib)
        };
        let checked = front_end
            .parse_script(source.clone(), FileId(0))
            .check(&request);
        let full = up::compile::check_parsed_script(
            front_end.parse_script(source.clone(), FileId(0)),
            &request,
        );
        let all = all_of(&full, FileId(0));
        let front = match &checked {
            Ok(checked) => checked.diagnostics.clone(),
            Err(error) => error.clone().into_diagnostics(FileId(0)),
        };
        ScriptRun {
            engines: engines_part(&front, &all),
            checked,
            all,
        }
    })
}

/// `source` through both front ends, the engine's rules compared (D-763):
/// ours.
fn script(source: &str, dependencies: &[&PackageDeclaration]) -> ScriptRun {
    let ours_dependencies: Vec<PackageDeclaration> =
        dependencies.iter().map(|d| (*d).clone()).collect();
    let ours = script_through(&TscFrontEnd, source, &ours_dependencies);
    let engines = script_through(&up::EngineFrontEnd, source, &engines_side(dependencies));
    let texts = [source];
    let (on_ours, on_engines) = (seen(&ours.engines, &texts), seen(&engines.engines, &texts));
    let differences = if on_ours == on_engines {
        Vec::new()
    } else {
        vec![(
            Part::Rules,
            format!(
                "the engine's rules give another result on our tree\n--- source:\n{source}\n--- on ours: {on_ours:#?}\n--- on the engine's front end's: {on_engines:#?}\n--- our check: {:#?}",
                ours.checked.as_ref().map(|checked| &checked.diagnostics)
            ),
        )]
    };
    settle(differences);
    ours
}

/// Most rule tests aren't about `main`: the source behind a no-op `main`.
pub fn run(source: &str) -> Vec<Diagnostic> {
    run_raw(&format!("function main(): void {{ }}\n{source}"))
}

/// Every diagnostic of `source`: our check's, then the engine's rules'.
pub fn run_raw(source: &str) -> Vec<Diagnostic> {
    script(source, &[]).all
}

/// The messages of every diagnostic of a script that does not compile.
pub fn compile_messages(source: &str) -> Vec<String> {
    let all = run_raw(source);
    if has_errors(&all) {
        all.into_iter().map(|diag| diag.message).collect()
    } else {
        Vec::new()
    }
}

/// Each diagnostic of [`run_raw`] as its message and 1-based line.
pub fn run_lines(source: &str) -> Vec<(String, usize)> {
    run_raw(source)
        .into_iter()
        .map(|diag| {
            let line = source[..diag.span.start as usize].lines().count().max(1);
            (diag.message, line)
        })
        .collect()
}

/// Our tree of a script and our check's diagnostics.
pub fn infer_script(source: &str) -> (TypedAst, Vec<Diagnostic>) {
    infer_script_with(source, &[])
}

/// [`infer_script`] with `packages` to import from as well.
pub fn infer_script_with(
    source: &str,
    packages: &[PackageDeclaration],
) -> (TypedAst, Vec<Diagnostic>) {
    let packages: Vec<&PackageDeclaration> = packages.iter().collect();
    match script(source, &packages).checked {
        Ok(checked) => (checked.typed_ast, checked.diagnostics),
        Err(error) => panic!("our check of\n{source}\nbuilds no tree: {error:#?}"),
    }
}

/// The Submilli rules on a tree of ours (upstream's `crate::check` adds
/// its own TypeScript rules, which ours are in our check).
pub fn check(typed_ast: &TypedAst) -> Result<Vec<Diagnostic>, CompileError> {
    up::typechecker::rules::check_script_submilli(typed_ast, &[])
}

/// A package through one front end: its check, and the engine's compile
/// of it (the front end's diagnostics, then Submilli's rules, capability
/// derivation, authority analysis).
struct PackageRun {
    checked: Result<submilli_front_end::CheckedPackage, CompileError>,
    compiled: Result<up::CompiledPackage, CompileError>,
    engines: Vec<Diagnostic>,
}

#[derive(Clone)]
struct PackageInput {
    name: String,
    root: ModulePath,
    modules: Vec<(ModulePath, String)>,
    stdlib: Vec<PackageDeclaration>,
    dependencies: Vec<PackageDeclaration>,
    transitive: Vec<PackageDeclaration>,
    /// The overrides of the package's `config` module.
    config: BTreeMap<String, String>,
}

fn package_through(front_end: &(dyn FrontEnd + Sync), input: PackageInput) -> PackageRun {
    on_big_stack(move || {
        let modules: Vec<PackageSourceModule<'_>> = input
            .modules
            .iter()
            .map(|(path, source)| PackageSourceModule {
                path: path.clone(),
                source,
            })
            .collect();
        let sources = up::compile::package_sources(&modules).expect("the sources");
        let package_modules = up::compile::package_modules(&sources);
        let runtime = up::runtime_declarations();
        let stdlib: Vec<&PackageDeclaration> = input.stdlib.iter().collect();
        let dependencies: Vec<&PackageDeclaration> = input.dependencies.iter().collect();
        let transitive: Vec<&PackageDeclaration> = input.transitive.iter().collect();
        let request = PackageRequest {
            name: &input.name,
            root_module: &input.root,
            modules: &package_modules,
            sources: &sources,
            prelude: runtime.prelude,
            host: runtime.host,
            stdlib: &stdlib,
            dependencies: &dependencies,
            transitive: &transitive,
            config: Some(&input.config),
            surface: PackageSurface::Public,
        };
        let checked = front_end.check_package(&request);
        let compiled = up::compile::compile_package_request(front_end, &request);
        let all = match &compiled {
            Ok(compiled) => compiled.warnings.clone(),
            Err(error) => error.clone().into_diagnostics(FileId(0)),
        };
        let front = match &checked {
            Ok(checked) => checked.diagnostics.clone(),
            Err(error) => error.clone().into_diagnostics(FileId(0)),
        };
        PackageRun {
            engines: engines_part(&front, &all),
            checked,
            compiled,
        }
    })
}

/// What the comparison of one of upstream's curated packages finds
/// (INT-009, D-773): our check's errors, and each difference of what the
/// engine gives on the two trees, item by item: a diagnostic of its rules
/// on one tree alone, a required capability of one alone, a callable whose
/// entry differs (by its kind and name, with the fields that differ), an
/// edge or route of one alone, or whether the package compiles.
pub struct Compared {
    pub our_errors: Vec<String>,
    pub items: BTreeSet<(Part, String)>,
}

/// The name of a callable's field `field` where `ours` and `engines` hold
/// it differently.
fn field_differs<T: PartialEq>(ours: &T, engines: &T, field: &str, out: &mut Vec<String>) {
    if ours != engines {
        out.push(field.to_string());
    }
}

/// The items in which `ours` and `engines` differ, each named by `name`
/// with which side holds it.
fn one_side_items<T: Ord>(
    ours: &BTreeSet<T>,
    engines: &BTreeSet<T>,
    name: impl Fn(&T) -> String,
) -> Vec<String> {
    ours.difference(engines)
        .map(|item| format!("ours alone: {}", name(item)))
        .chain(
            engines
                .difference(ours)
                .map(|item| format!("the engine's alone: {}", name(item))),
        )
        .collect()
}

/// The items of a multiset comparison: each element `ours` holds more
/// times than `engines`, or `engines` more than `ours`, named by `name`
/// with how many more when it is more than one.
fn one_side_counted<T: Ord>(
    ours: Vec<T>,
    engines: Vec<T>,
    name: impl Fn(&T) -> String,
) -> Vec<String> {
    let mut counts: BTreeMap<T, (usize, usize)> = BTreeMap::new();
    for item in ours {
        let count = counts.entry(item).or_default();
        count.0 = count.0.saturating_add(1);
    }
    for item in engines {
        let count = counts.entry(item).or_default();
        count.1 = count.1.saturating_add(1);
    }
    let more = |side: &str, item: &T, by: usize| {
        if by > 1 {
            format!("{side} alone: {} (x{by})", name(item))
        } else {
            format!("{side} alone: {}", name(item))
        }
    };
    let mut items = Vec::new();
    for (item, (on_ours, on_engines)) in &counts {
        if on_ours > on_engines {
            items.push(more("ours", item, on_ours.saturating_sub(*on_engines)));
        } else if on_engines > on_ours {
            items.push(more(
                "the engine's",
                item,
                on_engines.saturating_sub(*on_ours),
            ));
        }
    }
    items
}

/// A diagnostic as an item names it: its module (by `modules`, the
/// package's in file order) and line, its message, and its severity, help
/// and notes where it has them, so that two that differ in any of them
/// read differently.
fn seen_name(seen: &Seen, modules: &[&str]) -> String {
    let module = usize::try_from(seen.file)
        .ok()
        .and_then(|file| modules.get(file))
        .copied()
        .unwrap_or("?");
    let mut name = format!("{module}:{}: ", seen.line);
    if seen.severity != "Error" {
        name.push_str(&format!("{} ", seen.severity));
    }
    name.push_str(&seen.message);
    for help in &seen.help {
        name.push_str(&format!(" (help: {help})"));
    }
    for (line, note) in &seen.notes {
        name.push_str(&format!(" (note at line {line}: {note})"));
    }
    name
}

/// An effect as an item names it: its capability or reason, whether it
/// is unresolved, and its known bindings, so that two effects that
/// differ in any of them read differently.
fn effect_name(effect: &EffectSeen) -> String {
    let what = effect
        .capability
        .clone()
        .or_else(|| effect.reason.clone())
        .unwrap_or_default();
    let mut name = if effect.unresolved {
        format!("unresolved {what}")
    } else {
        what
    };
    if !effect.known_bindings.is_empty() {
        let bindings: Vec<String> = effect
            .known_bindings
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        name.push_str(&format!(" [{}]", bindings.join(", ")));
    }
    name
}

/// The callables of `seen` by their kind and name.
fn callables_by_name(seen: &AuthoritySeen) -> BTreeMap<String, Vec<&CallableSeen>> {
    let mut by_name: BTreeMap<String, Vec<&CallableSeen>> = BTreeMap::new();
    for callable in &seen.callables {
        by_name
            .entry(format!("{} {}", callable.kind, callable.name))
            .or_default()
            .push(callable);
    }
    by_name
}

fn authority_items(ours: &AuthoritySeen, engines: &AuthoritySeen) -> Vec<String> {
    let (of_ours, of_engines) = (callables_by_name(ours), callables_by_name(engines));
    let mut items = Vec::new();
    let names: BTreeSet<&String> = of_ours.keys().chain(of_engines.keys()).collect();
    for name in names {
        match (of_ours.get(name), of_engines.get(name)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) if a.len() == 1 && b.len() == 1 => {
                let (a, b) = (a[0], b[0]);
                let mut fields = Vec::new();
                field_differs(&a.exposure, &b.exposure, "exposure", &mut fields);
                field_differs(&a.checks, &b.checks, "checks", &mut fields);
                let effects = |label: &str, x: &BTreeSet<EffectSeen>, y: &BTreeSet<EffectSeen>| {
                    one_side_items(x, y, effect_name)
                        .into_iter()
                        .map(move |item| format!("{label} {item}"))
                        .collect::<Vec<_>>()
                };
                fields.extend(effects("direct", &a.direct_effects, &b.direct_effects));
                fields.extend(effects(
                    "transitive",
                    &a.transitive_effects,
                    &b.transitive_effects,
                ));
                items.push(format!("callable {name}: {}", fields.join("; ")));
            }
            (Some(_), Some(_)) => items.push(format!("callable {name}: its entries differ")),
            (Some(_), None) => items.push(format!("callable {name}: ours alone")),
            (None, Some(_)) => items.push(format!("callable {name}: the engine's alone")),
            (None, None) => {}
        }
    }
    items.extend(
        one_side_items(
            &ours.edges,
            &engines.edges,
            |(caller, target, unresolved, reason)| {
                format!(
                    "edge {caller} -> {} {}{}",
                    target.as_deref().unwrap_or("?"),
                    if *unresolved { "unresolved " } else { "" },
                    reason.as_deref().unwrap_or("")
                )
            },
        )
        .into_iter()
        .map(|item| format!("edge {item}")),
    );
    let routes = |seen: &AuthoritySeen| -> BTreeSet<(String, String)> {
        seen.routes
            .iter()
            .flat_map(|(callable, effects)| {
                effects
                    .iter()
                    .map(move |effect| (callable.clone(), effect_name(effect)))
            })
            .collect()
    };
    items.extend(
        one_side_items(&routes(ours), &routes(engines), |(callable, effect)| {
            format!("{callable}: {effect}")
        })
        .into_iter()
        .map(|item| format!("route {item}")),
    );
    items
}

/// One of upstream's curated packages through both front ends, compared
/// item by item ([`Compared`]); the engine's front end's declaration is
/// kept for the packages that depend on it, as [`package`] keeps it.
pub fn compare_curated(
    name: &str,
    modules: Vec<(ModulePath, String)>,
    dependencies: Vec<PackageDeclaration>,
    config: BTreeMap<String, String>,
) -> (Compared, Option<PackageDeclaration>) {
    let input = PackageInput {
        name: name.to_string(),
        root: ModulePath::from("lib"),
        modules,
        stdlib: core_stdlib(),
        dependencies,
        transitive: Vec::new(),
        config,
    };
    let dependencies: Vec<&PackageDeclaration> = input.dependencies.iter().collect();
    let engines_input = PackageInput {
        dependencies: engines_side(&dependencies),
        ..input.clone()
    };
    let ours = package_through(&TscFrontEnd, input.clone());
    let engines = package_through(&up::EngineFrontEnd, engines_input);
    let texts: Vec<&str> = input
        .modules
        .iter()
        .map(|(_, source)| source.as_str())
        .collect();
    let mut items = BTreeSet::new();
    let (on_ours, on_engines) = (seen(&ours.engines, &texts), seen(&engines.engines, &texts));
    let module_names: Vec<&str> = input
        .modules
        .iter()
        .map(|(path, _)| path.as_str())
        .collect();
    for item in one_side_counted(on_ours, on_engines, |seen| seen_name(seen, &module_names)) {
        items.insert((Part::Rules, item));
    }
    match (&ours.compiled, &engines.compiled) {
        (Ok(a), Ok(b)) => {
            for item in one_side_items(
                &capabilities_seen(&a.required_capabilities),
                &capabilities_seen(&b.required_capabilities),
                Clone::clone,
            ) {
                items.insert((Part::Capabilities, item));
            }
            let adapters = adapters_of(&a.authority_map);
            for item in authority_items(
                &authority_seen(&a.authority_map, &adapters),
                &authority_seen(&b.authority_map, &adapters),
            ) {
                items.insert((Part::Authority, item));
            }
        }
        (Err(_), Err(_)) => {}
        (a, _) => {
            items.insert((
                Part::Compiles,
                format!(
                    "{} compiles",
                    if a.is_ok() {
                        "ours alone"
                    } else {
                        "the engine's alone"
                    }
                ),
            ));
        }
    }
    let errors: Vec<Diagnostic> = match &ours.checked {
        Ok(checked) => checked.diagnostics.clone(),
        Err(error) => error.clone().into_diagnostics(FileId(0)),
    };
    let our_errors = errors
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let module = input
                .modules
                .get(diagnostic.span.file.0 as usize)
                .map_or("?", |(path, _)| path.as_str());
            format!(
                "{module}:{}: {}",
                line_of(&diagnostic.span, &texts),
                diagnostic.message
            )
        })
        .collect();
    if let Ok(checked) = &engines.checked {
        note_engines(checked.declaration.clone());
    }
    let declaration = ours.checked.ok().map(|checked| checked.declaration);
    (Compared { our_errors, items }, declaration)
}

/// A package through both front ends, the engine's rules, capability
/// derivation and authority analysis compared: ours.
fn package(input: PackageInput) -> PackageRun {
    let dependencies: Vec<&PackageDeclaration> = input.dependencies.iter().collect();
    let transitive: Vec<&PackageDeclaration> = input.transitive.iter().collect();
    let engines_input = PackageInput {
        dependencies: engines_side(&dependencies),
        transitive: engines_side(&transitive),
        ..input.clone()
    };
    let ours = package_through(&TscFrontEnd, input.clone());
    let engines = package_through(&up::EngineFrontEnd, engines_input);
    let texts: Vec<&str> = input
        .modules
        .iter()
        .map(|(_, source)| source.as_str())
        .collect();
    let (on_ours, on_engines) = (seen(&ours.engines, &texts), seen(&engines.engines, &texts));
    let mut differences = Vec::new();
    if on_ours != on_engines {
        differences.push((
            Part::Rules,
            format!(
                "the engine's rules\n--- on ours: {on_ours:#?}\n--- on the engine's front end's: {on_engines:#?}"
            ),
        ));
    }
    match (&ours.compiled, &engines.compiled) {
        (Ok(ours), Ok(engines)) => {
            if capabilities_seen(&ours.required_capabilities)
                != capabilities_seen(&engines.required_capabilities)
            {
                differences.push((
                    Part::Capabilities,
                    format!(
                        "the required capabilities\n--- on ours: {:#?}\n--- on the engine's front end's: {:#?}",
                        ours.required_capabilities, engines.required_capabilities
                    ),
                ));
            }
            let adapters = adapters_of(&ours.authority_map);
            let (map_of_ours, map_of_engines) = (
                authority_seen(&ours.authority_map, &adapters),
                authority_seen(&engines.authority_map, &adapters),
            );
            if map_of_ours != map_of_engines {
                differences.push((
                    Part::Authority,
                    format!(
                        "the authority map\n--- on ours: {map_of_ours:#?}\n--- on the engine's front end's: {map_of_engines:#?}"
                    ),
                ));
            }
        }
        (Err(_), Err(_)) => {}
        (ours, engines) => differences.push((
            Part::Compiles,
            format!(
                "whether the package compiles\n--- ours: {:#?}\n--- the engine's front end's: {:#?}",
                ours.as_ref().map(|_| ()),
                engines.as_ref().map(|_| ())
            ),
        )),
    }
    let sources: Vec<String> = input
        .modules
        .iter()
        .map(|(path, source)| format!("// {}\n{source}", path.as_str()))
        .collect();
    let differences = differences
        .into_iter()
        .map(|(part, difference)| {
            (
                part,
                format!(
                    "the engine gives another result on our tree: {difference}\n--- package {}:\n{}\n--- our check: {:#?}",
                    input.name,
                    sources.join("\n"),
                    ours.checked.as_ref().map(|checked| &checked.diagnostics)
                ),
            )
        })
        .collect();
    settle(differences);
    if let Ok(checked) = &engines.checked {
        note_engines(checked.declaration.clone());
    }
    ours
}

fn modules_of(modules: &[PackageSourceModule<'_>]) -> Vec<(ModulePath, String)> {
    modules
        .iter()
        .map(|module| (module.path.clone(), module.source.to_string()))
        .collect()
}

/// Our tree and declaration of the package `modules` make up, rooted at
/// `lib`, with our check's diagnostics and the engine's rules'.
pub fn run_package(
    name: &str,
    modules: &[(&str, &str)],
    dependencies: &[PackageDeclaration],
) -> (TypedAst, PackageDeclaration, Vec<Diagnostic>) {
    let ran = package(PackageInput {
        name: name.to_string(),
        root: ModulePath::from("lib"),
        modules: modules
            .iter()
            .map(|(path, source)| (ModulePath::from(*path), (*source).to_string()))
            .collect(),
        stdlib: up::runtime::stdlib_package_declarations(),
        dependencies: dependencies.to_vec(),
        transitive: Vec::new(),
        config: BTreeMap::new(),
    });
    match ran.checked {
        Ok(checked) => {
            let mut diagnostics = checked.diagnostics;
            diagnostics.extend(ran.engines);
            (checked.typed_ast, checked.declaration, diagnostics)
        }
        Err(error) => panic!("our check of the package {name} builds no tree: {error:#?}"),
    }
}

/// The engine's `compile_package` through our front end.
pub fn compile_package(
    package_name: &str,
    root_module: ModulePath,
    modules: &[PackageSourceModule<'_>],
    dependencies: &[&PackageDeclaration],
) -> Result<up::CompiledPackage, Vec<Diagnostic>> {
    compile_package_with_transitive(package_name, root_module, modules, dependencies, &[])
}

/// The engine's `compile_package_with_transitive` through our front end.
pub fn compile_package_with_transitive(
    package_name: &str,
    root_module: ModulePath,
    modules: &[PackageSourceModule<'_>],
    dependencies: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Result<up::CompiledPackage, Vec<Diagnostic>> {
    let ran = package(PackageInput {
        name: package_name.to_string(),
        root: root_module,
        modules: modules_of(modules),
        stdlib: core_stdlib(),
        dependencies: dependencies.iter().map(|d| (*d).clone()).collect(),
        transitive: transitive.iter().map(|d| (*d).clone()).collect(),
        config: BTreeMap::new(),
    });
    ran.compiled
        .map_err(|error| error.into_diagnostics(FileId(0)))
}

/// Every diagnostic of our compile of the package `modules` make up, rooted
/// at `lib` and named `main`, against the runtime's declarations and its
/// standard library, as upstream's fixture runner compiles a fixture of
/// several modules (`run_multi`), the engine's results compared: our
/// check's diagnostics, its errors where it stops, then the engine's.
pub fn fixture_package(modules: &[(String, String)]) -> Vec<Diagnostic> {
    let ran = package(PackageInput {
        name: "main".to_string(),
        root: ModulePath::from("lib"),
        modules: modules
            .iter()
            .map(|(path, source)| (ModulePath::from(path.as_str()), source.clone()))
            .collect(),
        stdlib: up::runtime::stdlib_package_declarations(),
        dependencies: Vec::new(),
        transitive: Vec::new(),
        config: BTreeMap::new(),
    });
    let mut diagnostics = match ran.checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FileId(0)),
    };
    diagnostics.extend(ran.engines);
    diagnostics
}

/// The engine's compile of the package `modules` make up, rooted at `lib`,
/// through our front end alone, for a form only ours builds: the engine's
/// front end has no static accessor (upstream's tests stand for one by
/// rewriting its tree).
pub fn compile_package_ours(name: &str, modules: &[(&str, &str)]) -> up::CompiledPackage {
    let ran = package_through(
        &TscFrontEnd,
        PackageInput {
            name: name.to_string(),
            root: ModulePath::from("lib"),
            modules: modules
                .iter()
                .map(|(path, source)| (ModulePath::from(*path), (*source).to_string()))
                .collect(),
            stdlib: core_stdlib(),
            dependencies: Vec::new(),
            transitive: Vec::new(),
            config: BTreeMap::new(),
        },
    );
    match ran.compiled {
        Ok(compiled) => compiled,
        Err(error) => panic!("the package {name} does not compile: {error:#?}"),
    }
}

/// The curated comparison's items (INT-009): a diagnostic one side gives
/// twice and the other once is a difference, and two diagnostics or
/// effects that differ only in their help or known bindings read apart.
#[test]
fn a_curated_comparison_counts_duplicates_and_names_every_field() {
    let diagnostic = |help: &[&str]| Seen {
        file: 0,
        line: 3,
        severity: "Error".to_string(),
        message: "m".to_string(),
        help: help.iter().map(|help| help.to_string()).collect(),
        notes: Vec::new(),
    };
    let name = |seen: &Seen| seen_name(seen, &["lib", "other"]);
    assert_eq!(
        one_side_counted(
            vec![diagnostic(&[]), diagnostic(&[])],
            vec![diagnostic(&[])],
            name
        ),
        vec!["ours alone: lib:3: m".to_string()]
    );
    assert_eq!(
        one_side_counted(vec![diagnostic(&[])], Vec::new(), name),
        vec!["ours alone: lib:3: m".to_string()]
    );
    assert_eq!(
        one_side_counted(
            Vec::new(),
            vec![diagnostic(&[]), diagnostic(&[]), diagnostic(&[])],
            name
        ),
        vec!["the engine's alone: lib:3: m (x3)".to_string()]
    );
    assert!(one_side_counted(vec![diagnostic(&["h"])], vec![diagnostic(&["h"])], name).is_empty());
    assert_eq!(
        one_side_counted(vec![diagnostic(&["h"])], vec![diagnostic(&[])], name),
        vec![
            "the engine's alone: lib:3: m".to_string(),
            "ours alone: lib:3: m (help: h)".to_string()
        ]
    );
    // The same diagnostic at the same line of two modules is two.
    let in_other = Seen {
        file: 1,
        ..diagnostic(&[])
    };
    assert_eq!(
        one_side_counted(vec![diagnostic(&[])], vec![in_other], name),
        vec![
            "ours alone: lib:3: m".to_string(),
            "the engine's alone: other:3: m".to_string()
        ]
    );
    let effect = |bindings: &[(&str, &str)]| EffectSeen {
        capability: Some("c".to_string()),
        known_bindings: bindings
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        unresolved: false,
        reason: None,
    };
    assert_eq!(effect_name(&effect(&[])), "c");
    assert_eq!(effect_name(&effect(&[("k", "v")])), "c [k=v]");
}
