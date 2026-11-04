//! Go panics: `PanicValue`, `go_panic` and the nil dereference. The syntax
//! crate's `core` re-exports them, so its files and the crates above reach
//! them at `crate::core::`. This is what is left of the panic emulation
//! (R-17): the area SAF issues turn each `go_panic` site into an
//! unrepresentable state or `Err(InternalError)`. Go's `recover` emulation and
//! the unported registry went with SAF-002 (D-069): nothing in the compiler
//! catches a panic, and the harness keeps what it reports of the panics it
//! catches (`submilli_tsc_conformance::go_panic`).

/// The panic payload of `go_panic`.
pub struct PanicValue {
    /// The Go panic value as the Go runtime prints it (port form). It is
    /// also the Go `%v` of the value that `recover()` returns.
    pub message: String,
    /// The fault address of the SIGSEGV that the Go runtime turned into
    /// this panic (`go_nil_dereference_at`), which it prints in its signal
    /// line.
    pub fault_address: Option<u64>,
    /// The port site, for the stderr report.
    pub location: &'static std::panic::Location<'static>,
}

impl PanicValue {
    /// The value as Go `printpanicval` prints it: each newline in the
    /// message is followed by a tab (Go `printindented`).
    #[must_use]
    pub fn value_text(&self) -> String {
        self.message.replace('\n', "\n\t")
    }
}

/// Go `panic(message)` at a site where the pinned Go panics on the same
/// input. It is not a port gap, so the run ends as the Go runtime ends it.
#[track_caller]
pub fn go_panic(message: String) -> ! {
    std::panic::panic_any(PanicValue {
        message,
        fault_address: None,
        location: std::panic::Location::caller(),
    })
}

/// `go_panic` with the Go runtime text for a nil pointer dereference, at a
/// site where the pinned Go dereferences nil on the same input. It is cold
/// and out of line, so the nil check at a hot site is one compare.
/// PORT: Go also prints a signal line with the fault address of the site.
/// Use `go_nil_dereference_at` where that address is known; here the line
/// is left out.
#[cold]
#[inline(never)]
#[track_caller]
pub fn go_nil_dereference() -> ! {
    go_panic(NIL_DEREFERENCE.to_string())
}

/// `go_nil_dereference` at a site where the pinned Go faults at `address`
/// (`code=0x1 addr=<address>` in its signal line, Linux amd64). The
/// address is the first load that Go's compiled code makes through the nil
/// pointer: a field offset, and for a string field maybe its length word.
/// Take it from the pinned Go's own output, and check it again at a pin
/// bump.
#[cold]
#[inline(never)]
#[track_caller]
pub fn go_nil_dereference_at(address: u64) -> ! {
    std::panic::panic_any(PanicValue {
        message: NIL_DEREFERENCE.to_string(),
        fault_address: Some(address),
        location: std::panic::Location::caller(),
    })
}

/// The Go `runtime.Error` text of a nil pointer dereference.
const NIL_DEREFERENCE: &str = "runtime error: invalid memory address or nil pointer dereference";
