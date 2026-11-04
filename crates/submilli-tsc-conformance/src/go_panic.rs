//! What the harness reports of the panics it catches: the panic count by
//! kind that the baseline writers and the multi-program tests read
//! (`record_unported`, `unported_report`), and Go's stderr for a `go_panic`
//! (`print_go_panic`). The compiler catches no panic and keeps no registry
//! (D-069), so these moved here from `submilli_tsc_core::panic_value` with
//! the harness that uses them; the names keep the registry's old name.

use std::any::Any;

use submilli_tsc::core::PanicValue;

/// Panics the harness caught, by kind, on every thread of the test process.
static UNPORTED_NAMES: std::sync::Mutex<std::collections::BTreeMap<&'static str, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Records one caught panic of kind `name`. A run with any is not a match.
pub fn record_unported(name: &'static str) {
    let mut names = UNPORTED_NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *names.entry(name).or_default() += 1;
}

/// Every kind recorded so far on any thread, with its count.
#[must_use]
pub fn unported_report() -> Vec<(&'static str, u64)> {
    let names = UNPORTED_NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    names.iter().map(|(k, v)| (*k, *v)).collect()
}

/// The Go runtime exit code after a panic that nothing recovers.
pub const EXIT_GO_PANIC: i32 = 2;

/// Continues a caught `go_panic`, as Go has no recover where the harness
/// catches one. Returns any other payload.
pub fn resume_go_panic(payload: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
    if payload.is::<PanicValue>() {
        std::panic::resume_unwind(payload);
    }
    payload
}

/// Prints a caught `go_panic` to stderr and returns true: the Go runtime
/// line `panic: <value>` (Go `printpanics`), with a `fault_address` the
/// signal line of Go `dopanic_m` (`go_signal_line`), and the port site in the
/// place of the goroutine trace. False for any other payload.
pub fn print_go_panic(payload: &(dyn Any + Send)) -> bool {
    let Some(panic) = payload.downcast_ref::<PanicValue>() else {
        return false;
    };
    let signal = panic.fault_address.map(go_signal_line).unwrap_or_default();
    let text = format!(
        "panic: {}\n{signal}\n\t{}:{}\n",
        panic.value_text(),
        panic.location.file(),
        panic.location.line()
    );
    use std::io::Write;
    let _ = std::io::stderr().write_all(&submilli_tsc::scanner_util::text_bytes(&text));
    true
}

// Go: runtime/panic.go:1581 dopanic_m (go1.27.1), Linux: the line for a
// panic of a SIGSEGV (`gp.sig`), with its newline. `code=0x1` is
// SEGV_MAPERR, the code of a nil page access.
// PORT: Go prints the address of the faulting instruction of its own
// binary as `pc` (0xc5efe9 in tsgo-oracle-fed0bf24149f); the port has no
// such instruction and prints 0x0. Go on other systems prints other
// signal names and codes; the port prints the Linux line everywhere.
fn go_signal_line(fault_address: u64) -> String {
    format!("[signal SIGSEGV: segmentation violation code=0x1 addr={fault_address:#x} pc=0x0]\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Go stderr (go1.27.1, linux/amd64) of a nil dereference, up to the
    // goroutine trace, without the `pc`.
    #[test]
    fn a_nil_dereference_prints_its_signal_line() {
        let payload = std::panic::catch_unwind(|| submilli_tsc::core::go_nil_dereference_at(0x68))
            .expect_err("no panic");
        let panic = payload.downcast_ref::<PanicValue>().expect("a PanicValue");
        assert_eq!(
            format!(
                "panic: {}\n{}",
                panic.value_text(),
                panic.fault_address.map(go_signal_line).unwrap_or_default()
            ),
            "panic: runtime error: invalid memory address or nil pointer dereference\n\
             [signal SIGSEGV: segmentation violation code=0x1 addr=0x68 pc=0x0]\n"
        );
        assert!(print_go_panic(payload.as_ref()));
        assert!(!print_go_panic(&"plain"));
    }
}
