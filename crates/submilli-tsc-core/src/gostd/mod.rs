//! Go standard library behavior (go1.27.1) that reaches the compiler's
//! results and that std does not reproduce, so a std replacement would change
//! a result:
//!
//! - `slices`: Go `slices.SortFunc`, `SortStableFunc` and `sort.Slice`, and
//!   `slices.BinarySearchFunc`. The order of equal elements after an unstable
//!   sort is the algorithm's. The comparisons of a sort or a search, and their
//!   order, are Go's, and a comparison can give a symbol its lazy id, which
//!   reaches output (`docs/architecture.md`, "Checker data"); std's sorts and
//!   `binary_search_by` compare other pairs, and its sorts may panic on a
//!   comparator that is not a total order. Also the capacity of Go `append`
//!   (`runtime.growslice`), on which the AST's ancestor stacks alias as Go's
//!   slices do and the JSON stream writer flushes where Go does.
//!   `stable_sort_by` is not Go and gives exactly std's `sort_by` result: it
//!   is std's stable sort through an index vector, one copy for all element
//!   types (about 4 to 10 KB of code each saved), beside the Go sorts whose
//!   index machinery it shares; it stays for that, not for a missing std
//!   equivalent.
//! - `strconv` (with the `IsPrint` tables of `strconv_isprint`): `Quote` and
//!   `IsPrint`, the `%q` text in error messages; Rust's `{:?}` escapes other
//!   chars and in other forms.
//! - `unicode` (with `unicode_tables`): Go's classes and case mapping, which
//!   are not Rust's: `IsUpper`, `IsLower` and `IsDigit` are the categories Lu,
//!   Ll and Nd (Rust's `is_uppercase` is the Uppercase property, true for
//!   U+2160), and `ToLower` is the simple one-to-one mapping (Rust's
//!   `to_lowercase` of U+0130 is two chars). The tables are the pin's Unicode
//!   17.0.0, whatever the toolchain's version.
//! - `regexp`: Go's RE2 syntax and leftmost-first matching for module
//!   specifier patterns; std has no regular expressions.
//!
//! `strconv::{is_graphic, quote_to_ascii}` and
//! `unicode::{is_upper, is_lower, is_digit, to_upper}` have only test callers:
//! their tests pin the generated tables and the quote texts against Go's.
//!
//! What std or a type replaced went with ARC-008: Go `errors` (typed errors
//! at each holder), the pin's `internal/debug` checks (`crate::debug`, panic
//! emulation), the garbage queue, the open-file limit and the backtrace text
//! with their last callers, and three `strconv` quotes that nothing called.
//! Go `context`, `errgroup`, `time` timers, the goroutine stack size and
//! `GOMAXPROCS` went with the threads (DEL-006);
//! `net/url`, `net/netip` and `golang.org/x/text` (`collate`, `unicode/norm`,
//! `language`) with localization (DEL-007).

pub mod regexp;
pub mod slices;
pub mod strconv;
pub mod unicode;
pub mod unicode_tables;
