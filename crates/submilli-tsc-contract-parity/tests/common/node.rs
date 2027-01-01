//! Scripts run under node, as JavaScript runs them (INT-027): what the
//! differential fuzz and the detectors' tests compare the back end's run
//! with. Each script is a module of its own; one node process runs them
//! all, in order: it strips the script's types (node's
//! `stripTypeScriptTypes` in `strip` mode, which leaves the rest of the text
//! as it is; in `transform` mode where the script has what only that takes,
//! an `enum` or a parameter property: its printer drops the parentheses that
//! end a chain before another `?.`, `(a?.b).c?.d`, I-1616),
//! imports the JavaScript and calls `main`, and gives for each `main`'s
//! result, or the failure that ended the run (at the top level or in
//! `main`), and what it printed. A script node cannot strip is a failure
//! of node's own (`NodeRun::unloaded`), never the program's outcome.
//!
//! node must be on the `PATH`: the `parity` stage needs it (D-238). A
//! missing node fails the test that needs it; nothing is skipped.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A run under node: `main`'s result as `String(main())` gives it, or the
/// failure that ended the run, and what the run printed until then; or,
/// in `unloaded`, why node could not strip the script's types (then the
/// outcome is that failure, and no run).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeRun {
    pub outcome: Result<String, String>,
    pub console: String,
    pub unloaded: Option<String>,
}

/// The runner: imports each script in turn, with `console.log` caught,
/// and writes one line of JSON a script.
const RUNNER: &str = r#"
import { pathToFileURL } from "node:url";
import { join } from "node:path";
import { readFileSync, writeFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
const [dir, count] = process.argv.slice(2);
const log = console.log;
const strip = (source) => {
  try {
    return stripTypeScriptTypes(source, { mode: "strip" });
  } catch {
    return stripTypeScriptTypes(source, { mode: "transform" });
  }
};
for (let i = 0; i < Number(count); i++) {
  let javascript;
  try {
    const source = readFileSync(join(dir, `s${i}.ts`), "utf8");
    javascript = strip(source);
  } catch (error) {
    process.stdout.write(JSON.stringify({ i, unloaded: String(error), console: "" }) + "\n");
    continue;
  }
  writeFileSync(join(dir, `s${i}.mjs`), javascript);
  const lines = [];
  console.log = (...args) => { lines.push(args.map(String).join(" ") + "\n"); };
  let entry;
  try {
    const module = await import(pathToFileURL(join(dir, `s${i}.mjs`)).href);
    entry = { ok: String(module.main()) };
  } catch (error) {
    entry = { err: String(error) };
  }
  console.log = log;
  process.stdout.write(JSON.stringify({ i, ...entry, console: lines.join("") }) + "\n");
}
"#;

/// How long one node process may take: a start, and a share for each
/// script. A script that does not end (none of the generator's) makes the
/// batch run out of it.
const TIME_TO_START: Duration = Duration::from_secs(30);
const TIME_PER_SCRIPT: Duration = Duration::from_millis(100);

/// The node process, killed and waited for if the run ends before it does
/// (a panic, the time limit), so it is never left running or unreaped.
struct Child(std::process::Child);

impl Drop for Child {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// The scripts' directory, removed when the run ends, also by a panic.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs every script of `sources` under node, in order. `scratch` is a
/// fresh directory name for the scripts' files, removed afterwards.
pub fn run_under_node(sources: &[String], scratch: &str) -> Vec<NodeRun> {
    let scratch = Scratch(scratch_dir(scratch));
    let dir = &scratch.0;
    std::fs::create_dir_all(dir).expect("the scripts' directory");
    for (index, source) in sources.iter().enumerate() {
        // A script declares `main` and exports nothing; node reads it as
        // a module that exports `main`.
        std::fs::write(
            dir.join(format!("s{index}.ts")),
            format!("{source}\nexport {{ main }};\n"),
        )
        .expect("a script's file");
    }
    std::fs::write(dir.join("run.mjs"), RUNNER).expect("the runner");
    let output = run_node(dir, sources.len());
    let runs: Vec<NodeRun> = output.lines().map(parse_line).collect();
    assert_eq!(
        runs.len(),
        sources.len(),
        "node ran {} of {} scripts:\n{output}",
        runs.len(),
        sources.len()
    );
    runs
}

fn scratch_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!("submilli-{name}-{}-{nanos}", std::process::id()))
}

/// node's output for `count` scripts of `dir`, within [`TIME_LIMIT`].
fn run_node(dir: &Path, count: usize) -> String {
    let mut child = Command::new("node")
        .arg("--no-warnings")
        .arg(dir.join("run.mjs"))
        .arg(dir)
        .arg(count.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| {
            panic!("node must be on the PATH for the differential fuzz (D-238): {error}")
        });
    // Both pipes are read while node runs, so neither fills.
    let mut stdout = child.stdout.take().expect("node's output");
    let mut stderr = child.stderr.take().expect("node's errors");
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        stderr.read_to_string(&mut text).map(|_| text)
    });
    let limit = TIME_TO_START + TIME_PER_SCRIPT * u32::try_from(count).expect("a batch of scripts");
    let started = Instant::now();
    let mut child = Child(child);
    let status = loop {
        if let Some(status) = child.0.try_wait().expect("node's status") {
            break status;
        }
        assert!(
            started.elapsed() <= limit,
            "node took more than {limit:?} for {count} scripts"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let errors = errors.join().ok().and_then(Result::ok).unwrap_or_default();
    assert!(status.success(), "node failed: {status}\n{errors}");
    reader
        .join()
        .expect("node's output read")
        .expect("node's output is text")
}

fn parse_line(line: &str) -> NodeRun {
    let entry: serde_json::Value = serde_json::from_str(line).expect("a line of the runner");
    let text = |key: &str| entry.get(key).and_then(serde_json::Value::as_str);
    let unloaded = text("unloaded").map(str::to_string);
    let outcome = match (text("ok"), text("err").or(text("unloaded"))) {
        (Some(value), None) => Ok(value.to_string()),
        (None, Some(failure)) => Err(failure.to_string()),
        _ => panic!("a line of the runner with no outcome: {line}"),
    };
    NodeRun {
        outcome,
        console: text("console").unwrap_or_default().to_string(),
        unloaded,
    }
}
