//! TypeScript conformance on the `TypedAst` (INT-028, D-233): compare the
//! types of the tree this compiler's front end lowers with the types
//! TypeScript gives the same program.
//!
//! The cases are the pin's corpus (`testdata/tests/cases/compiler` and
//! `conformance` of `TS_PIN_DIR`), read as the pin's compiler runner reads
//! them (`compiler_runner::test_case_parser`). A case of one `.ts` file is a
//! script: its text goes through `TscFrontEnd` as the engine checks a
//! script against the runtime's declarations (`submilli` mode's fixed
//! options; the case's own options are not read), and through the oracle
//! (`submilli_tsc::oracle`), the same program in `pin` mode, whose checker
//! writes the `.types` the pin's harness writes (`baseline::type_symbol`).
//! So the oracle and the lowering see one program.
//!
//! Each case ends one way (`Outcome`): lowered and compared (with or
//! without errors: programs with errors are lowered since INT-026),
//! refused (an STC0025 "cannot lower … yet", counted by construct and the
//! owner row `owners.tsv` gives it), with no tree (a syntax error, of which
//! TypeScript checks nothing, or a limit), failed (an internal failure), of
//! several files (not checked until INT-129) or not a script (`.tsx`, `.js`,
//! `.d.ts`). `counts.tsv` holds the counts; any change of a count fails.
//!
//! A compared case pairs each `.types` entry with our expression of the
//! same text on the same line (`compare`), and the two sides' error lines.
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

/// The pin's compiler runner's reading of a case, shared with the
/// `baselines` test.
#[allow(clippy::pedantic, clippy::collapsible_if, dead_code)]
#[path = "../baselines/compiler_runner"]
mod compiler_runner {
    pub mod patterns;
    pub mod test_case_parser;
}

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, PackageDeclaration, ScriptRequest, Severity,
};
use submilli_tsc::TscFrontEnd;
use submilli_tsc_conformance::baseline::type_symbol::{TypeWriterResult, new_type_writer_walker};

/// The file id of a case's script.
pub(crate) const CASE_FILE: FileId = FileId(0);

/// This crate's directory.
const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// The committed files of the runner, under the repository root.
const DATA: &str = "conformance/typed-ast";

/// The row that checks a case of several files as a package of its files
/// (D-715), which owns them.
const MULTI_FILE_OWNER: &str = "INT-129";

/// The corpus directories, under the pin's `testdata/tests/cases`.
const CORPUS: &[&str] = &["compiler", "conformance"];

/// The message of an STC0025 error, around its construct
/// (`lowering::not_lowered`).
const REFUSAL: (&str, &str) = (
    "this compiler cannot lower ",
    " to the runtime's typed AST yet",
);

#[test]
fn typed_ast_conformance() {
    let repository = Path::new(ROOT).join("../..");
    let data = repository.join(DATA);
    let update = std::env::var("UPDATE_TYPED_AST").is_ok_and(|v| v != "0");
    let filter = case_filter(std::env::var("TYPED_AST_FILTER").ok());
    let cases = find_cases(&corpus_root(), filter.as_deref());
    let declarations = runtime_declarations();
    let results = run_cases(&cases, &declarations);

    let documents = triage::Documents::read(&repository);
    let owners = owners::Owners::read(&data.join("owners.tsv"), &documents);
    let rules = triage::Rules::read(&data.join("triage.tsv"), &documents);
    let mut failures = owners.problems().to_vec();
    failures.extend(rules.problems().iter().cloned());
    let mut counts = Counts::default();
    let mut totals = Totals::default();
    failures.extend(check_multi_file_owner(&documents));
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

/// A failure when the owner of the cases of several files is no row of
/// `docs/plan.md` that is not done.
fn check_multi_file_owner(documents: &triage::Documents) -> Option<String> {
    (!documents.is_plan_row(MULTI_FILE_OWNER)).then(|| {
        format!(
            "--- counts.tsv ---\nthe owner of multi-file cases, `{MULTI_FILE_OWNER}`, \
             is no row of docs/plan.md that is not done"
        )
    })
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

/// The pin's `testdata/tests/cases`.
fn corpus_root() -> PathBuf {
    let pin = std::env::var("TS_PIN_DIR").map_or_else(
        |_| {
            let home = std::env::var("HOME").expect("HOME or TS_PIN_DIR");
            Path::new(&home).join("git/refs/typescript/tsc")
        },
        PathBuf::from,
    );
    pin.join("testdata/tests/cases")
}

/// A case: its path under the corpus root, as the counts and the committed
/// files name it, and its file.
struct Case {
    name: String,
    path: PathBuf,
}

/// Every case of the corpus, in name order, narrowed by `filter`.
fn find_cases(root: &Path, filter: Option<&str>) -> Vec<Case> {
    let mut paths = Vec::new();
    for dir in CORPUS {
        collect_files(&root.join(dir), &mut paths);
    }
    let mut cases: Vec<Case> = paths
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ts" || e == "tsx"))
        .map(|path| Case {
            name: path
                .strip_prefix(root)
                .expect("a case under the corpus root")
                .to_string_lossy()
                .replace('\\', "/"),
            path,
        })
        .filter(|case| filter.is_none_or(|f| case.name.contains(f)))
        .collect();
    cases.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(!cases.is_empty(), "no case under {}", root.display());
    cases
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir({}): {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// The runtime's prelude, host and standard-library declarations at the
/// contract pin (`submilli-tsc`'s `declarations/`), in the groups a request
/// takes them.
fn runtime_declarations() -> [Vec<PackageDeclaration>; 3] {
    let dir = Path::new(ROOT).join("../submilli-tsc/declarations");
    ["prelude", "host", "stdlib"].map(|group| {
        let mut files: Vec<_> = fs::read_dir(dir.join(group))
            .expect("the runtime's declarations")
            .map(|entry| entry.expect("dir entry").path())
            .collect();
        files.sort();
        files
            .iter()
            .map(|file| {
                let json = fs::read_to_string(file).expect("a declaration");
                serde_json::from_str(&json).expect("a PackageDeclaration")
            })
            .collect()
    })
}

/// The cases `TYPED_AST_FILTER` picks, by a substring of their name. An
/// empty one is none: it would pick every case and skip the checks of the
/// whole corpus (the counts, the orphaned files, the unused rules and
/// owners).
fn case_filter(value: Option<String>) -> Option<String> {
    value.filter(|filter| !filter.is_empty())
}

/// `f` of the request of a script against the runtime's `declarations`
/// (its prelude, host and standard library), as a case is checked.
fn with_request<T>(
    declarations: &[Vec<PackageDeclaration>; 3],
    f: impl FnOnce(&ScriptRequest<'_>) -> T,
) -> T {
    let [prelude, host, stdlib] = declarations;
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    f(&ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    })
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
    /// A case of several files: not checked until INT-129 checks it as a
    /// package of its files.
    MultiFile,
    /// A file that is no Submilli script, by its extension.
    NotScript(String),
    /// A case whose text the API cannot take: it holds an unpaired UTF-16
    /// surrogate, which no `String` does.
    NotText,
}

/// Each case's outcome, in case order, computed on every core.
fn run_cases<'c>(
    cases: &'c [Case],
    declarations: &[Vec<PackageDeclaration>; 3],
) -> Vec<(&'c Case, Outcome)> {
    with_request(declarations, |request| run_cases_with(cases, request))
}

fn run_cases_with<'c>(cases: &'c [Case], request: &ScriptRequest<'_>) -> Vec<(&'c Case, Outcome)> {
    let next = AtomicUsize::new(0);
    let outcomes: Vec<Mutex<Option<Outcome>>> = cases.iter().map(|_| Mutex::new(None)).collect();
    let jobs = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(index) else {
                        break;
                    };
                    let outcome = run_case(case, request);
                    *outcomes[index].lock().expect("an outcome") = Some(outcome);
                }
            });
        }
    });
    cases
        .iter()
        .zip(outcomes)
        .map(|(case, outcome)| {
            let outcome = outcome.into_inner().expect("an outcome");
            (case, outcome.expect("every case ran"))
        })
        .collect()
}

fn run_case(case: &Case, request: &ScriptRequest<'_>) -> Outcome {
    // As the pin's runner reads a case (`read_test_file`): a byte order mark
    // removed and UTF-16 decoded, in port form.
    let (text, read) =
        submilli_tsc::frontend::vfs::osvfs_fs().read_file(&case.path.to_string_lossy());
    assert!(read, "read {}", case.path.display());
    if text.contains(submilli_tsc_core::byte_text::UNIT_MARKER) {
        return Outcome::NotText;
    }
    let file_name = case
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let units = compiler_runner::test_case_parser::make_units_from_test(
        &text,
        file_name.as_deref().unwrap_or_default(),
    )
    .test_unit_data;
    let [unit] = units.as_slice() else {
        return Outcome::MultiFile;
    };
    let extension = Path::new(&unit.name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if extension.as_deref() != Some("ts") || unit.name.to_ascii_lowercase().ends_with(".d.ts") {
        let kind = if unit.name.to_ascii_lowercase().ends_with(".d.ts") {
            ".d.ts".to_string()
        } else {
            extension.map_or_else(String::new, |e| format!(".{e}"))
        };
        return Outcome::NotScript(kind);
    }
    check_case(&unit.content, request)
}

/// A script's outcome: its check through `TscFrontEnd`, and for a tree
/// with no refusal, the oracle's and the comparison.
fn check_case(source: &str, request: &ScriptRequest<'_>) -> Outcome {
    let parsed = TscFrontEnd.parse_script(source.to_string(), CASE_FILE);
    let syntax = parsed
        .diagnostics()
        .iter()
        .any(|d| d.severity == Severity::Error);
    let (typed, ours) = match parsed.check(request) {
        Ok(checked) => (checked.typed_ast, checked.diagnostics),
        Err(error) => {
            return match error.fatal {
                None if syntax => Outcome::Syntax,
                None => Outcome::Failed("no tree, with no syntax error or failure".to_string()),
                Some(CompilerFailure::Limit { .. }) => Outcome::Limit,
                Some(failure) => Outcome::Failed(failure_class(&failure.to_string())),
            };
        }
    };
    let refused: BTreeSet<String> = ours.iter().filter_map(refused_construct).collect();
    if !refused.is_empty() {
        return Outcome::Refused(refused);
    }
    match oracle(source, request) {
        Ok((results, tsc)) => {
            let errors = tsc
                .iter()
                .any(|(_, d)| d.severity == Severity::Error && d.span.file == CASE_FILE);
            Outcome::Compared {
                errors,
                report: compare::compare_case(source, &typed, &ours, &results, &tsc),
            }
        }
        Err(message) => Outcome::Failed(format!("the oracle: {}", failure_class(&message))),
    }
}

/// The construct of an STC0025 error, in the class the counts group it by
/// (`owners::construct_class`).
fn refused_construct(diagnostic: &Diagnostic) -> Option<String> {
    let construct = diagnostic
        .message
        .strip_prefix(REFUSAL.0)?
        .strip_suffix(REFUSAL.1)?;
    Some(owners::construct_class(construct))
}

/// A failure's message as the counts group it: its first line, with what
/// is in backticks left out.
fn failure_class(message: &str) -> String {
    owners::construct_class(message.lines().next().unwrap_or_default())
}

/// What the oracle gives of a case: `tsc`'s type-writer results, and its
/// diagnostics each with its code.
type OracleResult = (Vec<TypeWriterResult>, Vec<(i32, Diagnostic)>);

/// The oracle's type-writer results and diagnostics of `source`.
fn oracle(source: &str, request: &ScriptRequest<'_>) -> Result<OracleResult, String> {
    submilli_tsc::oracle::check_pin(source, request, |pool, diagnostics| {
        let had_errors = diagnostics.iter().any(|d| d.severity == Severity::Error);
        let mut walker = new_type_writer_walker(pool, had_errors);
        walker.get_types(submilli_tsc::oracle::ORACLE_SCRIPT_PATH)
    })
    .map_err(|error| match error.fatal {
        Some(failure) => failure.to_string(),
        None => "no program".to_string(),
    })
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
        collect_files(dir, &mut files);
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
            Outcome::MultiFile => count("multi-file", "", MULTI_FILE_OWNER),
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
    let root = Path::new(ROOT).join("../..");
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
    with_request(&runtime_declarations(), |request| {
        match TscFrontEnd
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
    fn the_owner_of_multi_file_cases_is_work_to_do() {
        let planned = documents("| ID | Status |\n|---|---|\n| INT-129 | Planned | x |\n");
        assert!(check_multi_file_owner(&planned).is_none());
        let done = documents("| ID | Status |\n|---|---|\n| INT-129 | Done | x |\n");
        assert!(check_multi_file_owner(&done).is_some());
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
