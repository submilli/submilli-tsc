//! The `multiprog` driver (the `goport_multiprog` bin until DEL-004 kept
//! one binary): checks two programs of one project in one process. Each
//! program loads its own files, and its drop frees what its checker made.
//!
//! `pair <tsconfig> <changed-file> <new-text-file> <out-dir> [--first <other-tsconfig>] [--owned-nodes] [--check-include-diagnostics]`
//! loads program A, writes the new text over the changed file, loads program
//! B and checks that they share no file. It writes to `<out-dir>`:
//! - `a.txt`, `b.txt`: the `goport -p` stdout of A and B;
//! - `a.status`, `b.status`: their exit codes (the number, no newline);
//! - `first.txt` (with `--first`): the report of the other project, which is
//!   loaded, reported and released first, so A and B get later file ids.
//!
//! `--owned-nodes` (`ast::set_editor_process`) parses each path that a
//! publish published before, so all of B, with owned nodes (lsshells M3c).
//! `--check-include-diagnostics` loads each program with
//! `program::load_input_checked`: a difference of its include processor
//! diagnostics from the frontend's panics.
//!
//! The mode puts the original text back into the changed file at the end,
//! also after a failed check. A failed check or an unported hit panics.
//! Exit codes: 0 when every check passes, 1 when one fails (a panic, see
//! `drivers`), 2 for a usage error. The reports are `report::report`.

use std::panic::catch_unwind;
use std::path::Path;

use std::fmt::Write as _;

use ts_goport::frontend::tspath::{normalize_path, resolve_path};
use ts_goport::prelude::*;

use super::report::{load, load_checked, report};

const USAGE: &str = "usage: multiprog pair <tsconfig> <changed-file> <new-text-file> <out-dir> [--first <other-tsconfig>] [--owned-nodes] [--check-include-diagnostics]";

/// How the driver loads a program (`--check-include-diagnostics`).
type Load = fn(&str) -> Program;

/// Runs the driver with `args`; `stdout` gets what it prints. Returns the
/// exit code (a failed check panics).
pub fn main(args: &[String], stdout: &mut String) -> i32 {
    match run(args, stdout) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("multiprog: {message}\n{USAGE}");
            2
        }
    }
}

/// Reads the command line and runs one mode. `Err` is a usage error.
fn run(args: &[String], stdout: &mut String) -> Result<(), String> {
    let mut first = None;
    let mut load_program: Load = load;
    let mut rest = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--first" {
            first = Some(iter.next().ok_or("--first needs a tsconfig")?.as_str());
        } else if arg == "--owned-nodes" {
            ts_goport::ast::set_editor_process();
        } else if arg == "--check-include-diagnostics" {
            load_program = load_checked;
        } else {
            rest.push(arg.as_str());
        }
    }
    match rest.as_slice() {
        ["pair", config, changed, new_text_file, out_dir] => {
            pair(
                config,
                changed,
                new_text_file,
                Path::new(out_dir),
                first,
                load_program,
                stdout,
            );
        }
        _ => return Err(format!("wrong arguments {args:?}")),
    }
    Ok(())
}

/// The `pair` mode. Each step number matches the plan.
fn pair(
    config: &str,
    changed: &str,
    new_text_file: &str,
    out: &Path,
    first: Option<&str>,
    load_program: Load,
    stdout: &mut String,
) {
    std::fs::create_dir_all(out).unwrap_or_else(|e| panic!("create {}: {e}", out.display()));
    let new_text = read(new_text_file);
    let changed_name = go_file_name(changed);

    // 1. An unrelated program first, so A and B are not in the first publish.
    if let Some(first) = first {
        let x = load_program(first);
        write(&out.join("first.txt"), &report(&mut CheckerPool::new(&x)).0);
    }

    // 2. Program A.
    let a = load_program(config);
    let mut a_pool = CheckerPool::new(&a);
    let a_report = report(&mut a_pool);
    write(&out.join("a.txt"), &a_report.0);
    write(&out.join("a.status"), a_report.1.to_string().as_bytes());

    // 3. The edit.
    let restore = Restore::new(changed);
    write(Path::new(changed), new_text.as_bytes());

    // 4. Program B.
    let b = load_program(config);
    let mut b_pool = CheckerPool::new(&b);

    // 5. The files of the two programs.
    check_files(&a, &b, &changed_name, &restore.text, &new_text);

    // 6. A works while B exists.
    expect_same(out, "a.again.txt", &a_report, &report(&mut a_pool));

    // 7. B.
    let b_report = report(&mut b_pool);
    write(&out.join("b.txt"), &b_report.0);
    write(&out.join("b.status"), b_report.1.to_string().as_bytes());

    // 8. B works after A is dropped.
    drop(a_pool);
    drop(a);
    expect_same(out, "b.again.txt", &b_report, &report(&mut b_pool));

    // 9.
    drop(restore);
    let _ = writeln!(stdout, "pair: pass");
}

/// Step 5 of `pair`: A and B share no file id, both have the changed file and
/// keep their text, published nodes are read-only, no program file is a
/// freeable file version, and B has owned nodes only with `--owned-nodes`.
fn check_files(a: &Program, b: &Program, changed: &str, old_text: &str, new_text: &str) {
    let a_order = source_file_order(a);
    let b_order = source_file_order(b);
    let a_changed = file_id(a, changed);
    let b_changed = file_id(b, changed);
    let a_max = a_order.iter().copied().max().unwrap_or(0);
    assert!(
        b_order.iter().all(|&id| id > a_max),
        "B has a file id of A or below it (max {a_max}): {b_order:?}"
    );
    assert_eq!(a_order.len(), b_order.len(), "a text edit keeps the files");
    for (program, order) in [(a, a_order), (b, b_order)] {
        let ast = program.ast();
        for &id in order {
            assert!(is_published(ast, id), "file {id} is not published");
            assert!(
                file_version_probe(go_file(ast, id).root).is_none(),
                "file {id} is a freeable file version"
            );
        }
    }
    assert_eq!(
        owned_node_count() > 0,
        free_file_versions(),
        "B parses with owned nodes exactly with --owned-nodes"
    );
    assert!(
        file_store_text(a.ast(), a_changed) == old_text,
        "file {a_changed} (A) does not have the old text"
    );
    assert!(
        file_store_text(b.ast(), b_changed) == new_text,
        "file {b_changed} (B) does not have the new text"
    );
    for (program, id) in [(a, a_changed), (b, b_changed)] {
        let ast = program.ast();
        assert!(
            published_write_panics(ast, go_file(ast, id).root),
            "set_store_node_parent on a node of published file {id} did not panic"
        );
    }
}

/// The id of the file of `p` named `file_name`.
fn file_id(p: &Program, file_name: &str) -> usize {
    let ast = p.ast();
    source_file_order(p)
        .iter()
        .copied()
        .find(|&id| go_file(ast, id).info.file_name == file_name)
        .unwrap_or_else(|| panic!("the program has no file {file_name}"))
}

/// The Go file name of `path`: absolute and normalized, like the program's.
fn go_file_name(path: &str) -> String {
    let cwd = std::env::current_dir().expect("no current directory");
    resolve_path(&normalize_path(&cwd.to_string_lossy()), &[path])
}

/// True when `set_store_node_parent` on `node` panics because its file is
/// published. The expected panic is not printed.
fn published_write_panics(ast: &Ast, node: Node) -> bool {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = catch_unwind(std::panic::AssertUnwindSafe(|| {
        set_store_node_parent(ast, node, Node::NIL);
    }));
    std::panic::set_hook(hook);
    let Err(payload) = result else {
        return false;
    };
    payload
        .downcast_ref::<String>()
        .is_some_and(|message| message.contains("published"))
}

/// Panics when a later report of a program differs from its first one. The
/// later report is kept in `<out>/<name>`.
fn expect_same(out: &Path, name: &str, first: &(Vec<u8>, i32), again: &(Vec<u8>, i32)) {
    if first != again {
        write(&out.join(name), &again.0);
        panic!(
            "{name}: the report changed (status {} then {})",
            first.1, again.1
        );
    }
}

/// Puts the original text back into the changed file on drop, also when a
/// check panics.
struct Restore {
    path: String,
    text: String,
}

impl Restore {
    fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
            text: read(path),
        }
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        if let Err(e) = std::fs::write(&self.path, &self.text) {
            eprintln!("multiprog: cannot restore {}: {e}", self.path);
        }
    }
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}
