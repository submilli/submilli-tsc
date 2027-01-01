//! The time of this compiler's front end beside that of the runtime's
//! current one (HRD-005, D-1801): the pin's corpus, upstream's suites and
//! its curated packages, each program asked of both in turn, several times,
//! in this one process, and the fastest of each compared. What is timed is
//! what the engine asks a front end for: the parse and the check of a script,
//! or the check of a package, to the typed AST.
//!
//! The two do not accept the same programs, and a program a front end
//! refuses may cost it little more than a parse. So each group is compared
//! twice: of every program, and of those both accept, which is the
//! comparison of like with like.
//!
//! `scripts/benchmark.sh` writes the suites' programs and runs this; the
//! numbers and the ceilings are `conformance/performance/front-ends.tsv`
//! ([`performance`]).

#![allow(clippy::expect_used)]

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use submilli_tsc::TscFrontEnd;
use submilli_tsc_contract_parity::contract::compiler_error::{CompileError, CompilerFailure};
use submilli_tsc_contract_parity::contract::{
    Diagnostic, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageSurface, Severity,
};
use submilli_tsc_contract_parity::curated;
use submilli_tsc_contract_parity::performance::{self, Row};
use submilli_tsc_contract_parity::programs::Program;
use submilli_tsc_contract_parity::up::{self, EngineFrontEnd};

/// How often each front end is asked about each program, unless
/// `BENCHMARK_ROUNDS` says so.
const ROUNDS: usize = 5;

/// How long a program is asked about at most, past its second round: what is
/// slow needs fewer rounds, as little of its time is noise.
const LONG_ENOUGH: Duration = Duration::from_secs(1);

/// How many threads ask, unless `BENCHMARK_JOBS` says so: few beside the
/// cores, as others use the machine and the two share its memory's bandwidth.
const JOBS: usize = 4;

/// The stack of a thread that asks: upstream's front end runs on its
/// caller's.
const STACK_BYTES: usize = 512 * 1024 * 1024;

/// The pin's cases that overflow the stack of upstream's front end, which ends the
/// process (I-4016).
const OVERFLOWING: &[&str] =
    &["compiler/performanceComparisonOfStructurallyIdenticalInterfacesWithGenericSignatures.ts"];

/// A program of a group, for each front end: a curated package's
/// dependencies are the declarations that front end made of them.
struct Case {
    group: &'static str,
    name: String,
    ours: Program,
    /// Where it is not the same.
    upstream: Option<Program>,
}

/// The fastest ask of a program, and whether it is accepted.
#[derive(Clone, Copy)]
struct Asked {
    time: Duration,
    accepted: bool,
}

/// Asks `front_end` about `program` once; `None` where it fails: it panics, or
/// its own thread caught a panic or an invariant of its own does not hold.
fn ask(front_end: &dyn FrontEnd, program: &Program) -> Option<Asked> {
    let accepts = |diagnostics: &[Diagnostic]| {
        diagnostics
            .iter()
            .all(|one| one.severity != Severity::Error)
    };
    // (A program's own errors, or a limit it passes, refuse it.)
    let asked = |time: Duration, checked: Result<bool, CompileError>| {
        let accepted = match checked {
            Ok(accepted) => accepted,
            Err(error) => match error.fatal {
                Some(CompilerFailure::Unavailable { .. } | CompilerFailure::Internal { .. }) => {
                    return None;
                }
                Some(CompilerFailure::Limit { .. }) | None => false,
            },
        };
        Some(Asked { time, accepted })
    };
    catch_unwind(AssertUnwindSafe(|| {
        program.ask(
            |source, request| {
                let source = source.to_owned();
                let start = Instant::now();
                let checked = front_end.parse_script(source, FileId(0)).check(request);
                let time = start.elapsed();
                asked(time, checked.map(|checked| accepts(&checked.diagnostics)))
            },
            |request| {
                let start = Instant::now();
                let checked = front_end.check_package(request);
                let time = start.elapsed();
                asked(time, checked.map(|checked| accepts(&checked.diagnostics)))
            },
        )
    }))
    .ok()
    .flatten()
}

/// The fastest ask of ours and of upstream's, or the name of the front end that
/// fails ([`ask`]).
type Compared = Result<(Asked, Asked), &'static str>;

const OURS: &str = "this compiler";
const UPSTREAM: &str = "upstream";

/// Asks both front ends about `case`, in turn, `rounds` times at most
/// ([`LONG_ENOUGH`]).
fn compare(case: &Case, rounds: usize) -> Compared {
    let ours = || ask(&TscFrontEnd, &case.ours).ok_or(OURS);
    let upstream = || {
        let program = case.upstream.as_ref().unwrap_or(&case.ours);
        ask(&EngineFrontEnd, program).ok_or(UPSTREAM)
    };
    let mut fastest: Option<(Asked, Asked)> = None;
    let started = Instant::now();
    for round in 0..rounds {
        if round >= 2 && started.elapsed() > LONG_ENOUGH {
            break;
        }
        // (Each goes first as often, so neither has the warmer caches.)
        let asked = if round % 2 == 0 {
            let first = ours()?;
            (first, upstream()?)
        } else {
            let first = upstream()?;
            (ours()?, first)
        };
        let least = fastest.get_or_insert(asked);
        least.0.time = least.0.time.min(asked.0.time);
        least.1.time = least.1.time.min(asked.1.time);
    }
    Ok(fastest.expect("a round"))
}

/// The programs upstream's suites compile, which the `upstream` test wrote to
/// `path`: each case's, in its suite's group.
fn suites(path: &Path) -> Vec<Case> {
    let text = std::fs::read(path).expect("the suites' programs (scripts/benchmark.sh)");
    let cases: BTreeMap<String, (String, Vec<Program>)> =
        serde_json::from_slice(&text).expect("the programs the `upstream` test writes");
    let mut found = Vec::new();
    for (name, (suite, programs)) in cases {
        let group = match suite.as_str() {
            "test262" => "test262",
            "typescript" => "typescript",
            _ => "fixtures",
        };
        found.extend(programs.into_iter().map(|ours| Case {
            group,
            name: name.clone(),
            ours,
            upstream: None,
        }));
    }
    found
}

/// The pin's cases of one `.ts` file, each as a script.
fn corpus(tests: &Path) -> Vec<Case> {
    let mut paths = Vec::new();
    let mut directories = vec![tests.join("compiler"), tests.join("conformance")];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(&directory).expect("the pin's cases") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                directories.push(path);
            } else if path.to_str().is_some_and(|path| path.ends_with(".ts")) {
                paths.push(path);
            }
        }
    }
    paths.sort();
    let request = up::script_request(&[]);
    let mut cases = Vec::new();
    for path in paths {
        // (Some are not UTF-8, of their own purpose.)
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let text = text.trim_start_matches('\u{feff}');
        let is_several = text.lines().any(|line| {
            line.strip_prefix("//")
                .is_some_and(|line| line.trim_start().to_lowercase().starts_with("@filename"))
        });
        let name = path.strip_prefix(tests).unwrap_or(&path);
        if !is_several && !OVERFLOWING.iter().any(|one| Path::new(one) == name) {
            cases.push(Case {
                group: "corpus",
                name: name.display().to_string(),
                ours: Program::script("case", text, &request),
                upstream: None,
            });
        }
    }
    cases
}

/// Upstream's curated packages, whose files are written under `root`.
fn packages(root: &Path) -> Vec<Case> {
    let mut ours: BTreeMap<String, PackageDeclaration> = BTreeMap::new();
    let mut upstreams: BTreeMap<String, PackageDeclaration> = BTreeMap::new();
    let mut cases = Vec::new();
    for package in curated::packages(root) {
        let program = |built: &BTreeMap<String, PackageDeclaration>| {
            let dependencies: Vec<&PackageDeclaration> = package
                .dependencies
                .iter()
                .filter_map(|name| built.get(name))
                .collect();
            let modules: Vec<up::compile::PackageSourceModule<'_>> = package
                .modules
                .iter()
                .map(|(path, source)| up::compile::PackageSourceModule {
                    path: path.clone(),
                    source,
                })
                .collect();
            let sources = up::compile::package_sources(&modules).expect("the package's sources");
            let runtime = up::runtime_declarations();
            Program::package(&up::PackageRequest {
                name: &package.name,
                root_module: &ModulePath::from("lib"),
                modules: &up::compile::package_modules(&sources),
                sources: &sources,
                prelude: runtime.prelude,
                host: runtime.host,
                stdlib: &[],
                dependencies: &dependencies,
                transitive: &[],
                config: Some(&package.config),
                surface: PackageSurface::Public,
            })
        };
        let declare = |front_end: &dyn FrontEnd, program: &Program| {
            let checked: Result<_, CompileError> = program.ask(
                |_, _| unreachable!("a package"),
                |request| front_end.check_package(request),
            );
            checked.ok().map(|checked| checked.declaration)
        };
        let (our, upstream) = (program(&ours), program(&upstreams));
        if let Some(declaration) = declare(&TscFrontEnd, &our) {
            ours.insert(package.name.clone(), declaration);
        }
        if let Some(declaration) = declare(&EngineFrontEnd, &upstream) {
            upstreams.insert(package.name.clone(), declaration);
        }
        cases.push(Case {
            group: "packages",
            name: package.name.clone(),
            ours: our,
            upstream: Some(upstream),
        });
    }
    cases
}

/// Each of `cases` compared, on `jobs` threads.
fn compare_all(cases: &[Case], rounds: usize, jobs: usize) -> Vec<Compared> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![Err("no thread"); cases.len()]);
    // (A stack overflow ends the process and names no program.)
    let is_traced = std::env::var_os("BENCHMARK_TRACE").is_some();
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(case) = cases.get(index) else {
                            break;
                        };
                        if is_traced {
                            eprintln!("+{}: {}", case.group, case.name);
                        }
                        let compared = compare(case, rounds);
                        if is_traced {
                            eprintln!("-{}: {}", case.group, case.name);
                        }
                        let mut results = results.lock().expect("no panic here");
                        if let Some(slot) = results.get_mut(index) {
                            *slot = compared;
                        }
                    }
                })
                .expect("a thread");
        }
    });
    results.into_inner().expect("no panic here")
}

/// The rows of the groups of `cases`, of all the programs and of those both
/// accept.
fn rows(cases: &[Case], compared: &[Compared]) -> Vec<Row> {
    let mut rows: BTreeMap<(&str, &str), Row> = BTreeMap::new();
    for (case, compared) in cases.iter().zip(compared) {
        let Ok((ours, upstream)) = compared else {
            continue;
        };
        let both = ours.accepted && upstream.accepted;
        for programs in ["all", "accepted"] {
            if programs == "all" || both {
                rows.entry((case.group, programs))
                    .or_insert_with(|| Row::new(case.group, programs))
                    .add(ours.time, upstream.time);
            }
        }
    }
    rows.into_values().collect()
}

/// Prints, of each group, the programs on which ours takes longest beside
/// upstream's, and those a front end fails on.
fn print_slowest(cases: &[Case], compared: &[Compared]) {
    const SHOWN: usize = 5;
    let mut groups: BTreeMap<&str, Vec<(Duration, Duration, &str)>> = BTreeMap::new();
    for (case, compared) in cases.iter().zip(compared) {
        match compared {
            Ok((ours, upstream)) => {
                groups
                    .entry(case.group)
                    .or_default()
                    .push((ours.time, upstream.time, &case.name))
            }
            Err(who) => println!("{who} fails on {}: {}", case.group, case.name),
        }
    }
    for (group, mut programs) in groups {
        programs
            .sort_by_key(|(ours, upstream, _)| std::cmp::Reverse(ours.saturating_sub(*upstream)));
        println!("{group}: the most time past upstream's");
        for (ours, upstream, name) in programs.iter().take(SHOWN) {
            println!("  {:9.2?} {:9.2?}  {name}", ours, upstream);
        }
    }
}

/// The number the variable `name` of the environment holds, or `default`.
fn setting(name: &str, default: usize) -> usize {
    std::env::var(name).map_or(default, |value| {
        value
            .parse()
            .unwrap_or_else(|_| panic!("{name}={value}: a number"))
    })
}

fn main() -> ExitCode {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [mode, programs, tests, scratch, table] = arguments.as_slice() else {
        eprintln!("usage: submilli-tsc-benchmark check|update PROGRAMS CASES SCRATCH TABLE");
        return ExitCode::from(2);
    };
    let filter = std::env::var("BENCHMARK_FILTER").unwrap_or_default();
    let mut cases = on_big_stack(|| packages(&scratch.join("curated")));
    cases.extend(suites(programs));
    cases.extend(corpus(tests));
    cases.retain(|case| format!("{}: {}", case.group, case.name).contains(&filter));
    let rounds = setting("BENCHMARK_ROUNDS", ROUNDS);
    let started = Instant::now();
    // (A front end's panic is in the report.)
    std::panic::set_hook(Box::new(|_| ()));
    let compared = compare_all(&cases, rounds, setting("BENCHMARK_JOBS", JOBS));
    let _ = std::panic::take_hook();
    println!(
        "{} programs, {rounds} rounds, {:.0?}",
        cases.len(),
        started.elapsed()
    );
    print_slowest(&cases, &compared);
    let rows = rows(&cases, &compared);
    let committed = std::fs::read_to_string(table).unwrap_or_default();
    let is_update = mode.as_os_str() == "update";
    // (A failure of ours fails the run, whatever the times.)
    let is_failing = compared
        .iter()
        .any(|compared| matches!(compared, Err(OURS)));
    match performance::settle(&committed, rows, is_update, filter.is_empty()) {
        Ok(text) if is_failing => {
            print!("{text}");
            eprintln!("{OURS} fails on a program");
            ExitCode::FAILURE
        }
        Ok(text) => {
            print!("{text}");
            if is_update {
                std::fs::write(table, text).expect("the table is written");
            }
            ExitCode::SUCCESS
        }
        Err(problems) => {
            eprintln!("{problems}");
            ExitCode::FAILURE
        }
    }
}

/// Runs `work` on a thread of the stack upstream's front end needs.
fn on_big_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, work)
            .expect("a thread")
            .join()
            .expect("no panic")
    })
}
