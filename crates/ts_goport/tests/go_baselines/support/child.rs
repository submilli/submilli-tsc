//! Runs a test in a child process of its own. No Go equivalent: Go runs
//! every test in the test process.
//!
//! PORT: a program and the OS override (`install_os_override`) are process
//! state in the port, so a test that builds a program runs in a child
//! process (this test binary again, the calling test). DEL-004 deleted the
//! tsc runner's command child protocol that shared this file.

/// Set in the child to the libtest name of the test that
/// `run_test_in_child` runs there.
const IN_CHILD_ENV: &str = "TSCTEST_IN_CHILD";

/// The stack of the compile thread in a child. The checker recurses
/// deeply, and the bins used the same size.
const STACK_SIZE: usize = 1 << 30;

/// Lines of the child's stderr that a failure shows.
const STDERR_TAIL_LINES: usize = 40;

fn run_on_compile_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let handle = std::thread::Builder::new()
        .name(name.to_string())
        .stack_size(STACK_SIZE)
        .spawn(f)
        .expect("spawn the compile thread");
    if let Err(payload) = handle.join() {
        std::panic::resume_unwind(payload);
    }
}

/// Runs `body` in a child process of its own (this test binary again,
/// test `test`, the libtest name of the calling test) and fails when that
/// process fails. In that child it runs `body` on a thread with a large
/// stack. A test that compiles in its own process uses this, because the
/// OS override is for the whole process.
pub fn run_test_in_child(test: &str, body: impl FnOnce() + Send + 'static) {
    run_test_in_child_with_env(test, &[], body);
}

/// `run_test_in_child` with the environment variables `env` set in the
/// child, for a flag that the process reads once.
pub fn run_test_in_child_with_env(
    test: &str,
    env: &[(&str, &str)],
    body: impl FnOnce() + Send + 'static,
) {
    if std::env::var_os(IN_CHILD_ENV).is_some_and(|value| value == test) {
        run_on_compile_thread(test, body);
        return;
    }
    let exe = std::env::current_exe().expect("current test binary");
    let output = std::process::Command::new(exe)
        .args(["--exact", test, "--nocapture", "--test-threads", "1"])
        .env(IN_CHILD_ENV, test)
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|err| panic!("cannot run {test}: {err}"));
    // `--exact` with a wrong name runs no test and still succeeds.
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("1 passed"),
        "{test} failed in its child process ({}); stdout tail:\n{}\nstderr tail:\n{}",
        output.status,
        tail(&stdout),
        tail(&String::from_utf8_lossy(&output.stderr)),
    );
}

/// The last `STDERR_TAIL_LINES` lines of `text`.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(STDERR_TAIL_LINES)..].join("\n")
}
