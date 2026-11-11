//! Shared helpers of the parity tests: upstream's fixture programs at the
//! pin, read from the submilli-public checkout with `git show` (the checkout
//! is data: nothing in it is built or run), a big stack for upstream's entry
//! points, and the `Debug` comparison of a value with its round trips.

#![allow(dead_code)]

pub mod back_end;
pub mod ledger;
pub mod stated;

use std::fmt::Debug;
use std::path::PathBuf;
use std::process::Command;

use submilli_tsc_contract_parity::Mirror;

/// The pin, from the contract crate.
pub const PIN: &str = submilli_tsc_contract_parity::ours::UPSTREAM_COMMIT;

/// The fixture programs of upstream's interpreter tests.
pub const FIXTURES: &str = "crates/interpreter/tests/fixtures";

pub fn upstream_dir() -> PathBuf {
    std::env::var_os("SUBMILLI_PUBLIC_DIR").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").expect("HOME")).join("git/submilli-public"),
        PathBuf::from,
    )
}

fn git(args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(upstream_dir())
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 from git")
}

/// The paths under `dir` at the pin.
pub fn files_under(dir: &str) -> Vec<String> {
    git(&["ls-tree", "-r", "--name-only", PIN, dir])
        .lines()
        .map(str::to_string)
        .collect()
}

/// The text of `path` at the pin.
pub fn show(path: &str) -> String {
    git(&["show", &format!("{PIN}:{path}")])
}

/// The texts of `paths` at the pin, read by one `git cat-file --batch`.
pub fn show_all(paths: &[String]) -> Vec<String> {
    use std::io::{BufRead, BufReader, Read, Write};
    let mut child = Command::new("git")
        .arg("-C")
        .arg(upstream_dir())
        .args(["cat-file", "--batch"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("git runs");
    let mut stdin = child.stdin.take().expect("stdin");
    let requests: String = paths.iter().map(|path| format!("{PIN}:{path}\n")).collect();
    let writer = std::thread::spawn(move || stdin.write_all(requests.as_bytes()));
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    let mut texts = Vec::with_capacity(paths.len());
    for path in paths {
        let mut header = String::new();
        stdout.read_line(&mut header).expect("a header");
        let size: usize = header
            .split_whitespace()
            .nth(2)
            .and_then(|size| size.parse().ok())
            .unwrap_or_else(|| panic!("{path}: {header}"));
        let mut body = vec![0; size + 1];
        stdout.read_exact(&mut body).expect("a body");
        body.pop();
        texts.push(String::from_utf8(body).expect("UTF-8 source"));
    }
    writer.join().expect("the writer").expect("the requests");
    child.wait().expect("git ends");
    texts
}

/// Runs `work` on a thread with the stack upstream's entry points need
/// (`compiler_limits::COMPILER_STACK_BYTES`, with room for the conversions).
pub fn on_big_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(512 * 1024 * 1024)
            .spawn_scoped(scope, work)
            .expect("a thread")
            .join()
            .expect("no panic")
    })
}

/// Converts upstream's `value` to ours and back, and checks that ours prints
/// as upstream's (same type names, fields, field order and values) and that
/// the round trip gives upstream's value back.
pub fn round_trip<O>(label: &str, value: O::Upstream) -> O
where
    O: Mirror + Clone + Debug,
    O::Upstream: Clone + Debug,
{
    let upstream = format!("{value:?}");
    let pretty = || format!("{value:#?}");
    let ours = O::from_upstream(value.clone());
    if format!("{ours:?}") != upstream {
        panic!(
            "{label}: ours prints differently:\n{}",
            first_difference(&format!("{ours:#?}"), &pretty())
        );
    }
    let back = ours.clone().to_upstream();
    if format!("{back:?}") != upstream {
        panic!(
            "{label}: the round trip changed the value:\n{}",
            first_difference(&format!("{back:#?}"), &pretty())
        );
    }
    ours
}

/// The first line where `a` and `b` differ, with its neighbors.
pub fn first_difference(a: &str, b: &str) -> String {
    let (a, b): (Vec<_>, Vec<_>) = (a.lines().collect(), b.lines().collect());
    let at = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    let from = at.saturating_sub(3);
    format!(
        "at line {at}:\nours:     {:?}\nupstream: {:?}",
        a.get(from..(at + 3).min(a.len())),
        b.get(from..(at + 3).min(b.len()))
    )
}

/// A package of a fixture's `packages.manifest`: its name, directory,
/// dependencies, and whether it is the root program.
pub struct ManifestPackage {
    pub name: String,
    pub dir: String,
    pub deps: Vec<String>,
    pub root: bool,
}

pub fn manifest(text: &str) -> Vec<ManifestPackage> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|line| {
            let cells: Vec<&str> = line.split_whitespace().collect();
            ManifestPackage {
                name: cells[0].to_string(),
                dir: cells[1].to_string(),
                deps: match cells.get(2) {
                    Some(&"-") | None => Vec::new(),
                    Some(deps) => deps.split(',').map(str::to_string).collect(),
                },
                root: cells.get(3) == Some(&"root"),
            }
        })
        .collect()
}
