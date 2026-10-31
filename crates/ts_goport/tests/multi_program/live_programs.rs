//! The `live_programs` driver (the `goport_live_programs` bin until DEL-004
//! kept one binary): several live programs in one process, the way the
//! language server holds them (one per project, checkers of each on one
//! thread, a program released while another one works).
//!
//! `live <out-dir> <mode>:<tsconfig>...` loads each project as a program
//! version, in order, and keeps them all live. `<mode>` is `check` (the
//! `goport -p` report: `--noEmit --pretty false`; DEL-003 deleted the `emit`
//! mode with emit). Then:
//! 1. It reports each program in load order and writes `<out-dir>/<i>/report.txt`
//!    and `<out-dir>/<i>/status`.
//! 2. It reports each program again in load order, then once more in
//!    reverse order. The reverse-order reports must equal the load-order
//!    ones, and step 1.
//! 3. It makes two checkers of each program on this thread and checks every
//!    file with each, the programs taking turns file by file. For each file
//!    it writes the semantic diagnostics and the type of each top-level
//!    variable (printed at its declaration, so a type from a module the file
//!    does not import is an `import(...)` type) to `<out-dir>/<i>/checker.txt`,
//!    in Go bytes: a type cut inside a char keeps the bytes of that char, as
//!    in Go. The two checkers of a program must write the same text.
//! 4. Symbol ids of those checkers: a binder symbol has one id in every
//!    checker, and the symbols that a checker adds have ids that no other
//!    symbol has.
//!
//! `release <out-dir> <tsconfig-p> <tsconfig-q>` checks (`check` mode) P on
//! this thread and Q on a second loading thread, then releases P (and drops
//! its checker) while a check of Q holds Q's checker, and reports P again
//! while that check waits. It writes `p.txt`, `p.status`, `q.txt` and
//! `q.status`. Every later report must equal the first one.
//!
//! A failed check or an unported hit panics. Exit codes: 0 when every check
//! passes, 1 when one fails (a panic, see `drivers`), 2 for a usage error.
//! The reports are `report::report`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use ts_goport::prelude::*;

const USAGE: &str = "usage: live_programs live <out-dir> check:<tsconfig>...
       live_programs release <out-dir> <tsconfig-p> <tsconfig-q>";

/// Runs the driver with `args`; `stdout` gets what it prints. Returns the
/// exit code (a failed check panics).
pub fn main(args: &[String], stdout: &mut String) -> i32 {
    let ast = Ast::registry();
    match run(ast, args, stdout) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("live_programs: {message}\n{USAGE}");
            2
        }
    }
}

/// Reads the command line and runs one mode. `Err` is a usage error.
fn run(ast: &'static Ast, args: &[String], stdout: &mut String) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["live", out, projects @ ..] if !projects.is_empty() => {
            let projects = projects
                .iter()
                .map(|project| match project.split_once(':') {
                    Some(("check", config)) => Ok(config.to_string()),
                    _ => Err(format!("bad project {project}")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            live(ast, Path::new(out), &projects, stdout);
        }
        ["release", out, p, q] => release(ast, Path::new(out), p, q, stdout),
        _ => return Err(format!("wrong arguments {args:?}")),
    }
    Ok(())
}

/// One report: stdout bytes and exit code.
#[derive(PartialEq)]
struct Report {
    stdout: Vec<u8>,
    status: i32,
}

/// A live program; it reports like `goport -p`.
struct Live {
    program: &'static GoProgram,
    dir: PathBuf,
}

/// The `live` mode. Each step number matches the file comment.
fn live(ast: &'static Ast, out: &Path, projects: &[String], stdout: &mut String) {
    let lives: Vec<Live> = projects
        .iter()
        .enumerate()
        .map(|(i, config)| load_live(ast, &out.join(i.to_string()), config))
        .collect();

    // 1.
    let first: Vec<Report> = lives.iter().map(|live| report(ast, live)).collect();
    for (live, report) in lives.iter().zip(&first) {
        write(&live.dir.join("report.txt"), &report.stdout);
        write(
            &live.dir.join("status"),
            report.status.to_string().as_bytes(),
        );
    }

    // 2.
    let settled: Vec<Report> = lives.iter().map(|live| report(ast, live)).collect();
    for ((live, first), settled) in lives.iter().zip(&first).zip(&settled) {
        if settled != first {
            write_second_report(live, settled);
            panic!(
                "program {}: a second report differs from the first (see {}/second)",
                live.program.id,
                live.dir.display()
            );
        }
    }
    for (live, expected) in lives.iter().zip(&settled).rev() {
        let again = report(ast, live);
        if again != *expected {
            write_second_report(live, &again);
            panic!(
                "program {}: a reverse-order report differs from the load-order one (see {}/second)",
                live.program.id,
                live.dir.display()
            );
        }
    }

    // 3.
    let checkers = check_on_this_thread(ast, &lives);

    // 4.
    let arenas: Vec<LiveArena> = lives
        .iter()
        .enumerate()
        .zip(&checkers)
        .flat_map(|((program, live), pair)| {
            let shared = ts_goport::program::bound_symbols_of(live.program)
                .expect("program bound")
                .symbol_count();
            pair.iter().map(move |checker| LiveArena {
                program,
                arena: &checker.symbols,
                shared,
            })
        })
        .collect();
    check_symbol_ids(&arenas);

    drop(checkers);
    for live in &lives {
        release_program(live.program);
    }
    assert_no_unported();
    let _ = writeln!(stdout, "live: pass programs={}", lives.len());
}

/// Writes a step 2 report that differs from the one it must equal under
/// `<dir>/second`: `report.txt` and `status`.
fn write_second_report(live: &Live, report: &Report) {
    let second = live.dir.join("second");
    create_dir(&second);
    write(&second.join("report.txt"), &report.stdout);
    write(&second.join("status"), report.status.to_string().as_bytes());
}

/// Loads `config` as a new program version with the `goport` options.
fn load_live(ast: &'static Ast, dir: &Path, config: &str) -> Live {
    create_dir(dir);
    let program = super::report::load(ast, config);
    Live {
        program,
        dir: dir.to_path_buf(),
    }
}

/// Step 3 of `live`: two checkers of each program on this thread, which
/// check the files of every program by turns. Returns the checkers, each
/// in a box (a `Checker` is too large for an array on the stack).
fn check_on_this_thread(ast: &'static Ast, lives: &[Live]) -> Vec<[Box<Checker>; 2]> {
    let mut checkers: Vec<[Box<Checker>; 2]> = lives
        .iter()
        .map(|live| {
            let _scope = enter_program(Some(live.program));
            [
                Box::new(Checker::new(ast, 0)),
                Box::new(Checker::new(ast, 1)),
            ]
        })
        .collect();
    let mut texts: Vec<[String; 2]> = vec![[String::new(), String::new()]; lives.len()];
    let most_files = lives
        .iter()
        .map(|live| live.program.source_file_order().len())
        .max()
        .unwrap_or(0);
    for position in 0..most_files {
        for ((live, pair), text) in lives.iter().zip(&mut checkers).zip(&mut texts) {
            let Some(&file) = live.program.source_file_order().get(position) else {
                continue;
            };
            let _scope = enter_program(Some(live.program));
            for (checker, text) in pair.iter_mut().zip(text.iter_mut()) {
                check_file(ast, checker, go_file(ast, file).root, text);
            }
        }
    }
    for ((live, text), pair) in lives.iter().zip(&texts).zip(&checkers) {
        assert!(
            text[0] == text[1],
            "program {}: two checkers of one program wrote different text",
            live.program.id
        );
        assert!(
            pair.iter()
                .all(|checker| std::ptr::eq(checker.program, live.program)),
            "a checker has another program"
        );
        write(&live.dir.join("checker.txt"), &go_string_bytes(&text[0]));
    }
    checkers
}

/// Step 3 of `live` for one checker and one file of the current program.
fn check_file(ast: &'static Ast, checker: &mut Checker, file: Node, text: &mut String) {
    let info = source_file_info(ast, file);
    let _ = writeln!(text, "== {}", info.file_name);
    for diagnostic in get_semantic_diagnostics_with_checker(ast, checker, file) {
        let _ = writeln!(text, "{}", format_diagnostic(ast, &diagnostic));
    }
    if info.is_declaration_file {
        return;
    }
    for statement in file.statements(ast) {
        if !is_variable_statement(ast, statement) {
            continue;
        }
        for declaration in statement.declaration_list(ast).declarations(ast).nodes(ast) {
            let symbol = checker.get_symbol_of_declaration(declaration);
            let t = checker.get_type_of_symbol(symbol);
            // Without `UseAliasDefinedOutsideCurrentScope`, a type that the
            // file cannot name gets a module specifier.
            let printed = checker.type_to_string_ex(t, declaration, TypeFormatFlags::NONE, None);
            let _ = writeln!(text, "{}: {printed}", checker.symbols.sym(symbol).name);
        }
    }
}

/// One checker arena of step 4 of `live`.
struct LiveArena<'a> {
    /// The position of its program.
    program: usize,
    arena: &'a SymbolArena,
    /// The symbol count of its program's binder arena.
    shared: usize,
}

/// Step 4 of `live`. The ids of the binder symbols of a program (the even
/// chunks below the count) must agree between its checker arenas, and the ids
/// of all binder symbols and of the symbols that a checker added
/// (`SymbolArena::own_symbols`) must be unique: programs bind into arenas of
/// their own, so one index names a symbol in each.
fn check_symbol_ids(arenas: &[LiveArena]) {
    let mut binder: BTreeMap<(usize, usize), u64> = BTreeMap::new();
    for live in arenas {
        for index in (1..live.shared).filter(|&index| !is_own_index(symbol_at(index).0)) {
            let id = get_symbol_id(live.arena, symbol_at(index));
            let known = *binder.entry((live.program, index)).or_insert(id);
            assert!(
                known == id,
                "binder symbol {index} of program {} has id {known} in one checker and {id} in another",
                live.program
            );
        }
    }
    // Who has each id: (checker, program, index), where checker is None for
    // binder symbols.
    let mut owners: BTreeMap<u64, (Option<usize>, usize, usize)> = BTreeMap::new();
    for (&(program, index), &id) in &binder {
        if let Some(other) = owners.insert(id, (None, program, index)) {
            panic!("binder symbols {index} and {other:?} have id {id}");
        }
    }
    for (checker, live) in arenas.iter().enumerate() {
        let arena = live.arena;
        for symbol in arena.own_symbols() {
            let id = get_symbol_id(arena, symbol);
            let index = symbol.index();
            if let Some(other) = owners.insert(id, (Some(checker), live.program, index)) {
                panic!(
                    "own symbol {index:#x} of checker {checker} has id {id}, like symbol {other:?}"
                );
            }
        }
    }
}

/// The symbol handle of arena index `index`.
fn symbol_at(index: usize) -> SymbolId {
    SymbolId(u32::try_from(index).expect("symbol index"))
}

/// The `release` mode.
fn release(ast: &'static Ast, out: &Path, p_config: &str, q_config: &str, stdout: &mut String) {
    create_dir(out);
    let p = load_check(ast, p_config);
    let p_first = report_check(ast, p);
    write(&out.join("p.txt"), &p_first.0);
    write(&out.join("p.status"), p_first.1.to_string().as_bytes());

    let (busy_sender, busy) = mpsc::channel::<()>();
    let (released_sender, released) = mpsc::channel::<()>();
    let q_config = q_config.to_string();
    let q_out = out.to_path_buf();
    // Q loads after P is loaded and bound, so the two loads do not overlap.
    let q_thread = std::thread::Builder::new()
        .name("second-loading-thread".to_string())
        .stack_size(ts_goport::program::COMPILE_STACK_BYTES)
        .spawn(move || {
            let q = load_check(ast, &q_config);
            let q_first = report_check(ast, q);
            write(&q_out.join("q.txt"), &q_first.0);
            write(&q_out.join("q.status"), q_first.1.to_string().as_bytes());
            let scope = enter_program(Some(q));
            let file = go_file(
                ast,
                *q.source_file_order()
                    .last()
                    .expect("the second program has files"),
            )
            .root;
            let before = with_type_checker_for_file(ast, file, move |checker| {
                diagnostics_text(ast, checker, file)
            });
            // This check holds the checker of Q while P is released.
            let during = with_type_checker_for_file(ast, file, move |checker| {
                busy_sender.send(()).expect("the first thread waits");
                released.recv().expect("the first thread releases P");
                diagnostics_text(ast, checker, file)
            });
            assert!(
                before == during,
                "a check of Q changed while P was released"
            );
            drop(scope);
            assert!(
                report_check(ast, q) == q_first,
                "a report of Q changed after P was released"
            );
            release_program(q);
        })
        .expect("cannot start the second loading thread");

    busy.recv().expect("Q's job starts");
    // P works while a job of Q waits on Q's pool.
    assert!(
        report_check(ast, p) == p_first,
        "a report of P changed while Q was live"
    );
    release_program(p);
    released_sender.send(()).expect("Q's job waits");
    if let Err(payload) = q_thread.join() {
        std::panic::resume_unwind(payload);
    }
    assert_no_unported();
    let _ = writeln!(stdout, "release: pass");
}

/// The formatted semantic diagnostics of `file`, with the checker of its
/// program.
fn diagnostics_text(ast: &'static Ast, checker: &mut Checker, file: Node) -> String {
    get_semantic_diagnostics_with_checker(ast, checker, file)
        .iter()
        .map(|diagnostic| format_diagnostic(ast, diagnostic) + "\n")
        .collect()
}

/// A new program version of `config` with the `goport` options.
fn load_check(ast: &'static Ast, config: &str) -> &'static GoProgram {
    super::report::load(ast, config)
}

/// The `goport -p` stdout and exit code of `p`.
fn report_check(ast: &'static Ast, p: &'static GoProgram) -> (Vec<u8>, i32) {
    super::report::report(ast, p)
}

/// The report of `live.program` (`report::report`).
fn report(ast: &'static Ast, live: &Live) -> Report {
    let (stdout, status) = super::report::report(ast, live.program);
    Report { stdout, status }
}

/// Panics when any unported code was hit.
fn assert_no_unported() {
    let hits = unported_report();
    assert!(hits.is_empty(), "unported code was hit: {hits:?}");
}

fn create_dir(path: &Path) {
    std::fs::create_dir_all(path).unwrap_or_else(|e| panic!("create {}: {e}", path.display()));
}

fn write(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        create_dir(parent);
    }
    std::fs::write(path, bytes).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}
