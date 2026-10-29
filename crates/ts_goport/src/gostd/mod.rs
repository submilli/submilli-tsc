//! Go runtime and standard library pieces used by the port (`errors`,
//! `slices`, `strconv`, `unicode`, `regexp` with its `unicode` tables, the
//! dispatch-thread garbage queue and the open-file limit), the
//! `internal/debug` checks and the backtrace text that takes the place of a
//! goroutine stack (`backtrace`). Go `context`, `errgroup`, `time` timers,
//! the goroutine stack size and `GOMAXPROCS` went with the threads
//! (DEL-006); `net/url`, `net/netip` and `golang.org/x/text` (`collate`,
//! `unicode/norm`, `language`), which no retained code called, went with
//! localization (DEL-007). See PORTING.md "Go runtime".

pub mod backtrace;
pub mod debug;
pub mod errors;
pub mod local;
pub mod regexp;
pub mod rlimit;
pub mod slices;
pub mod strconv;
pub mod unicode;
pub mod unicode_tables;

pub use errors::GoError;
