//! TypeScript conformance on the `TypedAst` (INT-028, D-233): compare the
//! types of the tree this compiler's front end lowers with the types
//! TypeScript gives the same program.
//!
//! The cases are the pin's corpus (`testdata/tests/cases/compiler` and
//! `conformance` of `TS_PIN_DIR`), read as the pin's compiler runner reads
//! them (`compiler_runner::test_case_parser`), each one program (`corpus`):
//! one `.ts` file is a script, or, a module a script may not be, a package
//! of that file; several are a package of them (INT-129). The program goes
//! through
//! `TscFrontEnd` as the engine checks it against the runtime's declarations
//! (`submilli` mode's fixed options; the case's own options are not read),
//! and through the oracle (`submilli_tsc::oracle`), the same program in
//! `pin` mode, whose checker writes the `.types` the pin's harness writes
//! (`baseline::type_symbol`). So the oracle and the lowering see one
//! program.
//!
//! Each case ends one way (`Outcome`): lowered and compared (with or
//! without errors: programs with errors are lowered since INT-026),
//! refused (an STC0025 "cannot lower … yet", counted by construct and the
//! owner row `owners.tsv` gives it), with no tree (a syntax error, of which
//! TypeScript checks nothing, or a limit), failed (an internal failure) or
//! not a script (a case with a file that is `.tsx`, `.js`, `.d.ts`, …).
//! `counts.tsv` holds the counts; any change of a count fails.
//!
//! A compared case pairs each `.types` entry with our expression of the
//! same text on the same line (`compare`), and the two sides' error lines;
//! the lines of a case of several files are named by their file (`b.ts:12`).
//! Every place they disagree is written to the case's `.divergences`, and
//! each must be explained, by a rule of `triage.tsv` or the case's
//! `.triage` (`triage`): a `docs/divergences.md` row, an owner row of
//! `docs/plan.md`, or the comparison's own artifact. The test
//! fails when a case diverges differently from its committed file, in
//! either direction, and on a divergence the `.triage` does not explain.
//!
//! The runner is copied from upstream's (`crates/conformance/tests/
//! typescript.rs` and `tests/support/` of submilli-runtime at
//! `4df3e80e994b2ac55bf08800645d19643b9816d9`, the contract pin): its
//! pairing, comparison and triage mechanics, never its cases, baselines,
//! exclusions or triage (D-233).
//!
//! Run: `cargo test --release -p submilli-tsc-conformance --test typed_ast`
//! (`scripts/check.sh --only typed`). `TYPED_AST_FILTER=<substring>` picks
//! cases (the counts and the files of other cases are then not checked);
//! `UPDATE_TYPED_AST=1` rewrites `counts.tsv` and the `.divergences`.

mod compare;
mod normalize;
mod owners;
mod triage;
mod typed_reachability;

/// The corpus as the product reads it, shared with the `submilli_mode`
/// test.
#[path = "../corpus/mod.rs"]
mod corpus;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, PackageRequest, ScriptRequest, Severity, TypedAst,
};
use submilli_tsc::{FeaturedFrontEnd, Features};
use submilli_tsc_conformance::baseline::type_symbol::{TypeWriterResult, new_type_writer_walker};

use compare::CaseLines;
use corpus::{CASE_FILE, Case, CaseFile, CasePackage, CaseProgram, CaseScript, CaseText};

/// `TscFrontEnd` with every feature on: these tests read what the lowering
/// does with the forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

/// The committed files of the runner, under the repository root.
const DATA: &str = "conformance/typed-ast";

#[test]
fn typed_ast_conformance() {
    let repository = Path::new(corpus::ROOT).join("../..");
    let data = repository.join(DATA);
    let update = std::env::var("UPDATE_TYPED_AST").is_ok_and(|v| v != "0");
    let filter = corpus::case_filter(std::env::var("TYPED_AST_FILTER").ok());
    let cases = corpus::find_cases(&corpus::corpus_root(), filter.as_deref());
    let declarations = corpus::runtime_declarations();
    let results = corpus::with_request(&declarations, |request| {
        corpus::run_all(&cases, |case| run_case(case, request))
    });

    let documents = triage::Documents::read(&repository);
    let owners = owners::Owners::read(&data.join("owners.tsv"), &documents);
    let rules = triage::Rules::read(&data.join("triage.tsv"), &documents);
    let mut failures = owners.problems().to_vec();
    failures.extend(rules.problems().iter().cloned());
    let mut counts = Counts::default();
    let mut totals = Totals::default();
    for (case, outcome) in &results {
        counts.add(outcome, &owners);
        failures.extend(outcome_failure(case, outcome));
        let Outcome::Compared { report, .. } = outcome else {
            continue;
        };
        totals.add(report);
        let base = data.join("cases").join(case.name.trim_end_matches(".ts"));
        failures.extend(check_divergences(&base, report, update));
        failures.extend(check_triage(&case.name, &base, report, &documents, &rules));
    }
    if filter.is_none() {
        failures.extend(check_counts(&data.join("counts.tsv"), &counts, update));
        failures.extend(orphaned_case_files(&data.join("cases"), &results, update));
    }
    failures.extend(counts.unowned());
    if filter.is_none() {
        failures.extend(rules.unused());
        failures.extend(unused_owners(&owners, &counts));
    }

    eprintln!(
        "typed_ast: {} case(s): {}; {} of {} tsc types compared, {} differ; \
         {} tsc error line(s) none of ours agrees with, {} error line(s) of ours tsc does not share",
        results.len(),
        counts.summary(),
        totals.compared,
        totals.baseline_entries,
        totals.type_divergences,
        totals.missed_errors,
        totals.extra_errors,
    );
    assert!(
        failures.is_empty(),
        "\n{} TypedAst conformance failure(s):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
    );
}

/// A failure for a case that ends in an internal failure, in every mode:
/// with a filter, and in update mode too.
fn outcome_failure(case: &Case, outcome: &Outcome) -> Option<String> {
    match outcome {
        Outcome::Failed(message) => Some(format!(
            "--- {} ---\nan internal failure: {message}",
            case.name
        )),
        _ => None,
    }
}

/// A failure for each line of `owners.tsv` no refusal of the corpus reaches.
fn unused_owners(owners: &owners::Owners, counts: &Counts) -> Vec<String> {
    owners
        .constructs()
        .filter(|&(construct, _)| counts.of_construct(construct) == 0)
        .map(|(construct, owner)| {
            format!(
                "--- owners.tsv ---\n`{construct}` ({owner}) is refused in no case: remove the line"
            )
        })
        .collect()
}

/// How a case ends.
enum Outcome {
    /// Lowered and compared; `errors` when TypeScript reports an error.
    Compared {
        errors: bool,
        report: compare::Report,
    },
    /// Lowered with an STC0025 error: each distinct construct refused.
    Refused(BTreeSet<String>),
    /// No tree: a syntax error, of which TypeScript checks nothing.
    Syntax,
    /// No tree: a limit of the compiler.
    Limit,
    /// An internal failure of the front end or of the oracle, which no
    /// program may cause.
    Failed(String),
    /// A case with a file that is no Submilli source, by its extension.
    NotScript(String),
    /// A case whose text the API cannot take: it holds an unpaired UTF-16
    /// surrogate, which no `String` does.
    NotText,
}

fn run_case(case: &Case, request: &ScriptRequest<'_>) -> Outcome {
    match corpus::read_case(case) {
        CaseFile::Program { program, .. } => match program {
            CaseProgram::Script(script) => check_script(&script, request),
            CaseProgram::Package(package) => check_package(&package, request),
        },
        CaseFile::NotScript(kind) => Outcome::NotScript(kind),
        CaseFile::NotText => Outcome::NotText,
    }
}

/// A script's outcome: its check through `TscFrontEnd`, and for a tree
/// with no refusal, the oracle's and the comparison. One refused because it
/// is a module is checked as a package of its file.
fn check_script(script: &CaseScript, request: &ScriptRequest<'_>) -> Outcome {
    let source = &script.text;
    let parsed = FRONT_END.parse_script(source.clone(), CASE_FILE);
    let syntax = has_errors(parsed.diagnostics());
    let checked = parsed
        .check(request)
        .map(|checked| (checked.typed_ast, checked.diagnostics))
        .map_err(|error| (error.fatal, syntax));
    if let Ok((_, ours)) = &checked
        && script.is_stopped_as_module(ours.iter().map(|d| d.message.as_str()))
    {
        return check_package(&script.as_package(), request);
    }
    outcome_of(checked, &CaseLines::of(CaseText::of_script(source)), || {
        oracle(source, request)
    })
}

/// A package's outcome, as a script's.
fn check_package(package: &CasePackage, request: &ScriptRequest<'_>) -> Outcome {
    package.with_request(request, |request| {
        let checked = FRONT_END
            .check_package(request)
            .map(|checked| (checked.typed_ast, checked.diagnostics))
            // (With a root module, a package has no tree and no failure for
            // a syntax error alone.)
            .map_err(|error| {
                let syntax = has_errors(&error.diagnostics);
                (error.fatal, syntax)
            });
        outcome_of(
            checked,
            &CaseLines::of(CaseText::of_package(package)),
            || package_oracle(request),
        )
    })
}

fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(|d| d.severity == Severity::Error)
}

/// The outcome of the program `text`, `checked` by the front end: its tree
/// and diagnostics, or its failure and whether it has a syntax error.
/// `oracle` is asked of a tree with no refusal.
fn outcome_of(
    checked: Result<(TypedAst, Vec<Diagnostic>), (Option<CompilerFailure>, bool)>,
    text: &CaseLines<'_>,
    oracle: impl FnOnce() -> Result<OracleResult, String>,
) -> Outcome {
    let (typed, ours) = match checked {
        Ok(checked) => checked,
        Err((None, true)) => return Outcome::Syntax,
        Err((None, false)) => {
            return Outcome::Failed("no tree, with no syntax error or failure".to_string());
        }
        Err((Some(CompilerFailure::Limit { .. }), _)) => return Outcome::Limit,
        Err((Some(failure), _)) => return Outcome::Failed(failure_class(&failure.to_string())),
    };
    let refused: BTreeSet<String> = ours.iter().filter_map(refused_construct).collect();
    if !refused.is_empty() {
        return Outcome::Refused(refused);
    }
    match oracle() {
        Ok((results, tsc)) => Outcome::Compared {
            errors: text.has_error(tsc.iter().map(|(_, diagnostic)| diagnostic)),
            report: compare::compare_case(text, &typed, &ours, &results, &tsc),
        },
        Err(message) => Outcome::Failed(format!("the oracle: {}", failure_class(&message))),
    }
}

/// The construct of an STC0025 error, in the class the counts group it by
/// (`owners::refusal_class`).
fn refused_construct(diagnostic: &Diagnostic) -> Option<String> {
    let construct = corpus::refused_construct(&diagnostic.message)?;
    let notes = diagnostic.notes.iter().map(|(_, note)| note.as_str());
    Some(owners::refusal_class(construct, notes))
}

/// A failure's message as the counts group it: its first line, with what
/// is in backticks left out.
fn failure_class(message: &str) -> String {
    owners::construct_class(message.lines().next().unwrap_or_default())
}

/// What the oracle gives of a case: `tsc`'s type-writer results of each
/// file, and its diagnostics each with its code.
type OracleResult = (Vec<(FileId, Vec<TypeWriterResult>)>, Vec<(i32, Diagnostic)>);

/// The oracle's type-writer results and diagnostics of the script `source`.
fn oracle(source: &str, request: &ScriptRequest<'_>) -> Result<OracleResult, String> {
    submilli_tsc::oracle::check_pin(source, request, |pool, diagnostics| {
        submilli_tsc_conformance::allow_questions(pool.program().ast());
        let mut walker = new_type_writer_walker(pool, has_errors(diagnostics));
        let results = walker.get_types(submilli_tsc::oracle::ORACLE_SCRIPT_PATH);
        vec![(CASE_FILE, results)]
    })
    .map_err(|error| oracle_failure(error.fatal))
}

/// The oracle's type-writer results and diagnostics of the package
/// `request`.
fn package_oracle(request: &PackageRequest<'_>) -> Result<OracleResult, String> {
    submilli_tsc::oracle::check_pin_package(request, |pool, paths, diagnostics| {
        submilli_tsc_conformance::allow_questions(pool.program().ast());
        // (One walker for the program, as the pin's harness has.)
        let mut walker = new_type_writer_walker(pool, has_errors(diagnostics));
        paths
            .iter()
            .map(|(file, path)| (*file, walker.get_types(path)))
            .collect()
    })
    .map_err(|error| oracle_failure(error.fatal))?
    .ok_or_else(|| oracle_failure(None))
}

fn oracle_failure(fatal: Option<CompilerFailure>) -> String {
    fatal.map_or_else(|| "no program".to_string(), |failure| failure.to_string())
}

/// A path with `suffix` after its last component.
fn with_suffix(base: &Path, suffix: &str) -> PathBuf {
    let mut name = base.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// A failure when `report` differs from the case's committed
/// `.divergences`; in update mode, the file is written instead. Every
/// compared case has one, as upstream's: its first line holds how many of
/// `tsc`'s entries were compared, so that an entry no longer compared fails
/// as a divergence does.
fn check_divergences(base: &Path, report: &compare::Report, update: bool) -> Option<String> {
    let rendered = report.render();
    let path = with_suffix(base, ".divergences");
    let expected = fs::read_to_string(&path).unwrap_or_default();
    if rendered == expected {
        return None;
    }
    if update {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).unwrap_or_else(|e| panic!("mkdir {}: {e}", dir.display()));
        }
        fs::write(&path, &rendered).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        return None;
    }
    Some(format!(
        "--- {} ---\ndiverges differently from its committed file \
         (rerun with UPDATE_TYPED_AST=1 if the change is intended)\n\
         expected:\n{expected}\nactual:\n{rendered}",
        rel(&path)
    ))
}

/// Failures for a case's divergences its `.triage` does not explain, and
/// for its explanations gone stale.
fn check_triage(
    case: &str,
    base: &Path,
    report: &compare::Report,
    documents: &triage::Documents,
    rules: &triage::Rules,
) -> Vec<String> {
    let path = with_suffix(base, ".triage");
    let explained = match triage::read_explained(&path, documents) {
        Ok(explained) => explained,
        Err(e) => return vec![format!("--- {} ---\n{e}", rel(&path))],
    };
    triage::check_case(case, &report.subjects(), &explained, rules)
        .into_iter()
        .map(|failure| format!("--- {} ---\n{failure}", rel(&path)))
        .collect()
}

/// The committed `.divergences` and `.triage` of no compared case, which
/// would otherwise go unnoticed. Update mode removes a `.divergences`; a
/// `.triage` is written by hand, so it stays a failure until it is removed.
fn orphaned_case_files(dir: &Path, results: &[(&Case, Outcome)], update: bool) -> Vec<String> {
    let compared: BTreeSet<PathBuf> = results
        .iter()
        .filter(|(_, outcome)| matches!(outcome, Outcome::Compared { .. }))
        .map(|(case, _)| dir.join(case.name.trim_end_matches(".ts")))
        .collect();
    let mut files = Vec::new();
    if dir.exists() {
        corpus::collect_files(dir, &mut files);
    }
    let mut failures = Vec::new();
    for file in files {
        let text = file.to_string_lossy();
        let Some(base) = [".divergences", ".triage"]
            .iter()
            .find_map(|suffix| text.strip_suffix(suffix))
        else {
            failures.push(format!("--- {} ---\nis no case's file", rel(&file)));
            continue;
        };
        if compared.contains(Path::new(base)) {
            continue;
        }
        if update && text.ends_with(".divergences") {
            fs::remove_file(&file).unwrap_or_else(|e| panic!("remove {}: {e}", file.display()));
        } else {
            failures.push(format!(
                "--- {} ---\nis of no compared case: remove it",
                rel(&file)
            ));
        }
    }
    failures
}

#[derive(Default)]
struct Totals {
    baseline_entries: usize,
    compared: usize,
    type_divergences: usize,
    missed_errors: usize,
    extra_errors: usize,
}

impl Totals {
    fn add(&mut self, report: &compare::Report) {
        let (entries, compared, types, missed, extra) = report.totals();
        self.baseline_entries += entries;
        self.compared += compared;
        self.type_divergences += types;
        self.missed_errors += missed;
        self.extra_errors += extra;
    }
}

/// How many cases end each way: `(outcome, construct, owner)` to cases.
#[derive(Default, PartialEq)]
struct Counts(BTreeMap<(String, String, String), usize>);

impl Counts {
    fn add(&mut self, outcome: &Outcome, owners: &owners::Owners) {
        let mut count = |outcome: &str, construct: &str, owner: &str| {
            *self
                .0
                .entry((
                    outcome.to_string(),
                    construct.to_string(),
                    owner.to_string(),
                ))
                .or_default() += 1;
        };
        match outcome {
            Outcome::Compared { errors: false, .. } => count("compared", "", ""),
            Outcome::Compared { errors: true, .. } => count("compared-with-errors", "", ""),
            Outcome::Refused(constructs) => {
                count("refused", "", "");
                for construct in constructs {
                    count(
                        "refused-construct",
                        construct,
                        owners.owner(construct).unwrap_or("?"),
                    );
                }
            }
            Outcome::Syntax => count("syntax-error", "", ""),
            Outcome::Limit => count("limit", "", ""),
            Outcome::Failed(message) => count("failed", message, ""),
            Outcome::NotScript(kind) => count("not-a-script", kind, ""),
            Outcome::NotText => count("not-text", "", ""),
        }
    }

    /// The case counts of the outcomes, in one line.
    fn summary(&self) -> String {
        let mut by_outcome: BTreeMap<&str, usize> = BTreeMap::new();
        for ((outcome, _, _), cases) in &self.0 {
            if outcome != "refused-construct" {
                *by_outcome.entry(outcome).or_default() += cases;
            }
        }
        by_outcome
            .iter()
            .map(|(outcome, cases)| format!("{cases} {outcome}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn render(&self) -> String {
        let mut out = String::from(
            "# The outcomes of the TypedAst conformance (INT-028): outcome, construct, owner, cases.\n\
             # A refused case counts once as `refused` and once per construct it refuses.\n\
             # Written by `UPDATE_TYPED_AST=1`; any change fails the `typed` stage.\n",
        );
        for ((outcome, construct, owner), cases) in &self.0 {
            let _ = writeln!(out, "{outcome}\t{construct}\t{owner}\t{cases}");
        }
        out
    }

    /// A failure for each refused construct `owners.tsv` gives no owner.
    fn unowned(&self) -> Vec<String> {
        self.0
            .iter()
            .filter(|((outcome, _, owner), _)| outcome == "refused-construct" && owner == "?")
            .map(|((_, construct, _), cases)| {
                format!(
                    "--- owners.tsv ---\n`{construct}`, refused in {cases} case(s), has no owner: \
                     add a line with the plan row that owns it"
                )
            })
            .collect()
    }

    /// The cases a construct's refusal counts in.
    fn of_construct(&self, construct: &str) -> usize {
        self.0
            .iter()
            .filter(|((outcome, c, _), _)| outcome == "refused-construct" && c == construct)
            .map(|(_, cases)| cases)
            .sum()
    }
}

fn check_counts(path: &Path, counts: &Counts, update: bool) -> Option<String> {
    let rendered = counts.render();
    let expected = fs::read_to_string(path).unwrap_or_default();
    if rendered == expected {
        return None;
    }
    if update {
        fs::write(path, &rendered).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        return None;
    }
    let old: BTreeSet<&str> = expected.lines().collect();
    let new: BTreeSet<&str> = rendered.lines().collect();
    let mut diff = String::new();
    for line in old.difference(&new) {
        let _ = writeln!(diff, "- {line}");
    }
    for line in new.difference(&old) {
        let _ = writeln!(diff, "+ {line}");
    }
    Some(format!(
        "--- {} ---\nthe counts changed (rerun with UPDATE_TYPED_AST=1 if the change is intended):\n{diff}",
        rel(path)
    ))
}

fn rel(path: &Path) -> String {
    let root = Path::new(corpus::ROOT).join("../..");
    // A path joined to the root as written, whether its file exists or not.
    if let Ok(relative) = path.strip_prefix(&root) {
        return relative.display().to_string();
    }
    let root = root.canonicalize().unwrap_or(root);
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    path.strip_prefix(&root)
        .unwrap_or(&path)
        .display()
        .to_string()
}

/// The tree `TscFrontEnd` lowers of `source`, a script checked as a case is.
#[cfg(test)]
fn lower(source: &str) -> submilli_front_end::TypedAst {
    corpus::with_request(&corpus::runtime_declarations(), |request| {
        match FRONT_END
            .parse_script(source.to_string(), CASE_FILE)
            .check(request)
        {
            Ok(checked) => checked.typed_ast,
            Err(error) => panic!("no tree of {source:?}: {error:?}"),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use corpus::{case_filter, runtime_declarations, with_request};
    use submilli_front_end::PackageDeclaration;

    /// A fresh directory for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("typed_ast-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn documents(plan: &str) -> triage::Documents {
        triage::Documents::of("| ID | Meaning |\n|---|---|\n| var | a row |\n", plan)
    }

    fn counted(entries: &[(&str, &str, &str, usize)]) -> Counts {
        Counts(
            entries
                .iter()
                .map(|&(outcome, construct, owner, cases)| {
                    (
                        (
                            outcome.to_string(),
                            construct.to_string(),
                            owner.to_string(),
                        ),
                        cases,
                    )
                })
                .collect(),
        )
    }

    fn case(name: &str) -> Case {
        Case {
            name: name.to_string(),
            path: PathBuf::from(name),
        }
    }

    fn compared(compared: usize) -> Outcome {
        Outcome::Compared {
            errors: false,
            report: compare::Report::of_counts(3, compared),
        }
    }

    /// `f` of a script's request against the runtime's declarations.
    fn with_runtime(f: impl FnOnce(&ScriptRequest<'_>)) {
        with_request(&runtime_declarations(), f);
    }

    /// The `.divergences` of a compared case.
    fn rendered(outcome: &Outcome) -> String {
        match outcome {
            Outcome::Compared { report, .. } => report.render(),
            Outcome::Refused(refused) => panic!("refused: {refused:?}"),
            Outcome::Failed(message) => panic!("failed: {message}"),
            _ => panic!("no comparison"),
        }
    }

    #[test]
    fn the_files_of_a_package_are_compared_each_with_its_own_types() {
        with_runtime(|request| {
            // One expression at one line and column of each file, of another
            // type in each; and an error of ours in one.
            let package = CasePackage::new(&[
                (
                    "/a.ts",
                    "export const n = 1 as number;\nexport { n as x };\n",
                ),
                (
                    "/b.ts",
                    "import { n } from \"./a\";\nexport const s = `${n}` as string;\nvar t = s;\n",
                ),
            ]);
            let outcome = check_package(&package, request);
            assert!(matches!(outcome, Outcome::Compared { errors: false, .. }));
            let rendered = rendered(&outcome);
            assert!(rendered.contains("0 differ\n"), "{rendered}");
            assert!(!rendered.starts_with("types: 0 of"), "{rendered}");
            assert!(
                rendered.contains("\nline /b.ts:3: ours: 'var' declarations"),
                "{rendered}"
            );
        });
    }

    #[test]
    fn a_module_a_script_may_not_be_is_checked_as_a_package() {
        with_runtime(|request| {
            // An import with a phase, which a script's lowering refuses: a
            // package's takes it. The line has no file: the case has one.
            let source = "import source a from \"./a.wasm\";\nvar t = 1;\nexport {};\n";
            let module = CaseScript::new("a.ts", source);
            let parsed = FRONT_END.parse_script(module.text.clone(), CASE_FILE);
            let refused = parsed.check(request).expect("a tree").diagnostics;
            assert!(refused.iter().any(|d| refused_construct(d).is_some()));
            let rendered = rendered(&check_script(&module, request));
            assert!(rendered.contains("\nline 2: ours: 'var'"), "{rendered}");
            // One that imports itself finds itself, a cycle of one module.
            let source = "export const n = 1;\nimport { n as m } from \"./a\";\nm;\n";
            let own = CaseScript::new("a.ts", source);
            let rendered = self::rendered(&check_script(&own, request));
            assert!(
                rendered.contains("line 2: ours: circular import: a -> a"),
                "{rendered}"
            );
            // A script stays one: a `declare`, which a package may hold, is
            // its error.
            let script = CaseScript::new("a.ts", "declare const n: number;\nn;\n");
            let rendered = self::rendered(&check_script(&script, request));
            assert!(
                rendered.contains("line 1: ours: `declare` is not allowed in a script"),
                "{rendered}"
            );
        });
    }

    #[test]
    fn a_package_ends_refused_or_with_a_syntax_error_as_a_script_does() {
        with_runtime(|request| {
            let refused = CasePackage::new(&[
                ("a.ts", "export const n = 1;"),
                ("b.ts", "export * as ns from \"./a\";"),
            ]);
            let Outcome::Refused(constructs) = check_package(&refused, request) else {
                panic!("not refused")
            };
            assert_eq!(
                constructs,
                BTreeSet::from([
                    "a re-export of a module's namespace (`…`) from a package".to_string()
                ])
            );
            // In any file, the root or not.
            for files in [
                [("a.ts", "const = ;"), ("b.ts", "export {};")],
                [("a.ts", "export {};"), ("b.ts", "const = ;")],
            ] {
                assert!(matches!(
                    check_package(&CasePackage::new(&files), request),
                    Outcome::Syntax
                ));
            }
        });
    }

    #[test]
    fn a_change_of_a_count_fails_unless_updated() {
        let dir = scratch("counts");
        let path = dir.join("counts.tsv");
        let counts = counted(&[("compared", "", "", 2)]);
        // No file yet: a failure.
        assert!(check_counts(&path, &counts, false).is_some());
        // Update writes it, and then it holds.
        assert!(check_counts(&path, &counts, true).is_none());
        assert!(check_counts(&path, &counts, false).is_none());
        let changed = counted(&[("compared", "", "", 3)]);
        let failure = check_counts(&path, &changed, false).unwrap();
        assert!(failure.contains("- compared\t\t\t2"), "{failure}");
        assert!(failure.contains("+ compared\t\t\t3"), "{failure}");
    }

    #[test]
    fn a_change_of_a_case_s_compared_entries_fails_unless_updated() {
        let dir = scratch("divergences");
        let base = dir.join("case");
        let Outcome::Compared { report, .. } = compared(2) else {
            unreachable!()
        };
        // A case of no divergence has its file too.
        assert!(check_divergences(&base, &report, false).is_some());
        assert!(check_divergences(&base, &report, true).is_none());
        assert!(check_divergences(&base, &report, false).is_none());
        assert!(
            fs::read_to_string(with_suffix(&base, ".divergences"))
                .unwrap()
                .starts_with("types: 2 of 3 tsc entries compared, 0 differ")
        );
        let Outcome::Compared { report: fewer, .. } = compared(1) else {
            unreachable!()
        };
        assert!(check_divergences(&base, &fewer, false).is_some());
    }

    #[test]
    fn a_file_of_no_compared_case_fails() {
        let dir = scratch("orphans");
        fs::write(dir.join("kept.divergences"), "").unwrap();
        fs::write(dir.join("kept.triage"), "").unwrap();
        fs::write(dir.join("gone.divergences"), "").unwrap();
        fs::write(dir.join("gone.triage"), "").unwrap();
        fs::write(dir.join("stray.txt"), "").unwrap();
        let (kept, gone) = (case("kept.ts"), case("gone.ts"));
        let results = vec![(&kept, compared(1)), (&gone, Outcome::Syntax)];
        let failures = orphaned_case_files(&dir, &results, false);
        assert_eq!(failures.len(), 3, "{failures:?}");
        assert!(
            failures
                .iter()
                .any(|f| f.contains("stray.txt") && f.contains("is no case's file"))
        );
        assert!(failures.iter().any(|f| f.contains("gone.divergences")));
        assert!(failures.iter().any(|f| f.contains("gone.triage")));
        // Update mode removes a `.divergences`; a `.triage` stays a failure.
        let failures = orphaned_case_files(&dir, &results, true);
        assert!(!dir.join("gone.divergences").exists());
        assert!(dir.join("kept.divergences").exists());
        assert_eq!(failures.len(), 2, "{failures:?}");
        assert!(failures.iter().any(|f| f.contains("gone.triage")));
    }

    #[test]
    fn a_refused_construct_needs_an_owner_and_an_owner_a_refusal() {
        let documents = documents("| ID | Status |\n|---|---|\n| PRF-001 | Planned | x |\n");
        let owners = owners::Owners::parse("a `X`\tPRF-001\nthe `…`\tPRF-001\n", &documents);
        let counts = counted(&[
            ("refused-construct", "a `X`", "PRF-001", 2),
            ("refused-construct", "a `Y`", "?", 1),
        ]);
        let unowned = counts.unowned();
        assert_eq!(unowned.len(), 1, "{unowned:?}");
        assert!(unowned[0].contains("a `Y`"));
        let unused = unused_owners(&owners, &counts);
        assert_eq!(unused.len(), 1, "{unused:?}");
        assert!(unused[0].contains("the `…`"));
    }

    #[test]
    fn an_internal_failure_fails_its_case() {
        let failed = Outcome::Failed("lowering: boom".to_string());
        assert!(
            outcome_failure(&case("a.ts"), &failed)
                .unwrap()
                .contains("boom")
        );
        assert!(outcome_failure(&case("a.ts"), &Outcome::Limit).is_none());
        assert!(outcome_failure(&case("a.ts"), &compared(1)).is_none());
    }

    #[test]
    fn an_empty_filter_picks_the_whole_corpus() {
        assert_eq!(case_filter(None), None);
        assert_eq!(case_filter(Some(String::new())), None);
        assert_eq!(
            case_filter(Some("enum".to_string())).as_deref(),
            Some("enum")
        );
    }

    #[test]
    fn the_oracle_checks_a_script_as_typescript_does() {
        with_request(&runtime_declarations(), the_oracle_checks_a_script);
    }

    fn the_oracle_checks_a_script(request: &ScriptRequest<'_>) {
        let source = "const a: number = \"x\";\nconst b = [1, 2].map(n => n + 1);\n";
        let (results, tsc) = oracle(source, request).unwrap();
        let codes: Vec<i32> = tsc.iter().map(|&(code, _)| code).collect();
        assert_eq!(codes, [2322]);
        let typed: Vec<String> = results
            .iter()
            .flat_map(|(_, results)| results)
            .map(|result| format!("{}: {}", result.source_text, result.typ))
            .collect();
        assert!(typed.iter().any(|t| t == "b: number[]"), "{typed:?}");

        // A test's script is a program of other modules: no oracle of it.
        let owner = PackageDeclaration::default();
        let surface = submilli_front_end::PackageTestSurface {
            modules: BTreeMap::new(),
        };
        let importer = submilli_front_end::ModulePath::from("tests/a.test");
        let test = ScriptRequest {
            owner: submilli_front_end::ScriptOwner::Test(submilli_front_end::PackageTest {
                owner: &owner,
                surface: &surface,
                importer: &importer,
            }),
            ..*request
        };
        let failure = oracle(source, &test).unwrap_err();
        assert!(failure.contains("no test owner"), "{failure}");
    }
}
