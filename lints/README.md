# Lint policy

The no-panic rule (`AGENTS.md`) is enforced by lints. The end state (HRD-003)
is submilli-tsc2's production gate: the restriction set below at `deny` in the
workspace, forbidden in a production pass together with the lists of
`lints/production/clippy.toml`. This repository cannot pass that gate yet, so
until HRD-003 the same lints feed a ratchet (D-016, D-066): their hits are
counted per file, and no count may rise. An adversarial crash corpus runs
beside it. `scripts/check.sh` runs both (`ratchet`, `crashes`).

## The restriction set

The workspace deny table of submilli-tsc2. Until HRD-003 it lives in
`scripts/safety_ratchet.py` (`RESTRICTION`); HRD-003 moves it to the
`[workspace.lints.clippy]` table of `Cargo.toml`.

```text
unwrap_used expect_used panic unreachable todo unimplemented indexing_slicing
arithmetic_side_effects dbg_macro exit string_slice cast_possible_truncation
cast_possible_wrap cast_sign_loss cast_precision_loss
```

Test modules and integration tests may allow
`clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing,
clippy::string_slice, clippy::panic, clippy::arithmetic_side_effects`.
Production code may not allow any of these. The one permitted suppression
is a compile-time assertion, written exactly as

```rust
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(size_of::<u32>() == 4);
```

(`allow`, not `expect`: a pass without the production configuration would
find the expectation unfulfilled).

## `lints/production/clippy.toml`

Copied from submilli-tsc2 at `5dd7095`. Clippy reads it only from
`CLIPPY_CONF_DIR=lints/production`, and only a file named `clippy.toml`,
hence its own directory. Each entry has a reason and a replacement. It
rejects the print, assertion and panic macro families; `thread_local!`;
process exit and abort; `env::args` and `env::vars`; std methods that panic
on an index, length, char boundary, bound order, radix or zero argument
(`Vec::remove`, `VecDeque::insert`, `slice::split_at`, `String::truncate`,
`slice::windows`, `BTreeMap::range`, `Ord::clamp`, `u32::from_str_radix`,
`char::to_digit`, `u32::div_euclid`, `wrapping_div`, explicit `Index::index`
calls, ...); overflowing `pow`, `abs`, `sum`, `product`,
`next_power_of_two`, the `strict_*` family and explicit operator-trait calls
(`Add::add`, `Div::div`, `Neg::neg`, shifts and their `*Assign` forms);
`RefCell::borrow{,_mut}`; leaking (`Box::leak`, `Box::into_raw`,
`mem::forget`, `ManuallyDrop::new`; this repository adds `Rc::into_raw`,
`Arc::into_raw`, `CString::into_raw` and `OsString::leak`); unwinding and stack tricks
(`catch_unwind`, `resume_unwind`, `panic_any`, `handle_alloc_error`,
`thread::Builder::stack_size`); thread starts that panic when the OS cannot
create a thread (`thread::spawn`, `thread::Scope::spawn`); the lock, once
and atomic types that would hold process globals; and `RandomState`, whose
OS entropy initialization can panic, with the `new` and `with_capacity`
constructors of std's `HashMap` and `HashSet` that make one (this repository's
entries; `submilli_tsc_core::hashing::KeyedState`, D-069, is the keyed state that
replaces it).

What this repository adds to submilli-tsc2's list:

- `Option::unwrap`, `Option::expect`, `Result::unwrap`, `Result::expect`,
  `Result::unwrap_err` and `Result::expect_err`. `clippy::unwrap_used` and
  `clippy::expect_used` (and `clippy::panic`) skip code from a macro
  expansion; a `disallowed_methods` entry does not, so an unwrap in a
  `macro_rules!` body still counts. Outside macros each such site counts
  twice, once per lint.
- The Go panic emulation of this port (R-17): `go_assert!`,
  `go_panic`, `go_nil_dereference`, `go_nil_dereference_at`,
  `debug::fail`, `debug::assert_failed`,
  `debug::assert_never` and `debug::fail_bad_syntax_kind`; and every
  other function of the production crates that returns `!`
  (`type_cast_panic`, `arena_chunk_full`): each call of one is a panic path that no lint sees.
  Their entries carry `allow-invalid = true`, because a crate below the
  defining one cannot resolve the path and Clippy would warn. So the ratchet
  checks three things itself, with a scanner that skips comments and
  string literals: each such path names a definition (a free `fn` in the
  module file, or an exported `macro_rules!`); each listed macro's body
  calls a listed function or `panic!`, since a macro entry matches nothing
  in the macro's own crate (`go_assert!` counts there through
  `assert_failed`, outside it twice); and every free production `fn`
  returning `!` has an entry under its own path, while no method, and no
  `fn` inside a block or an inline module, may return `!` (its calls could
  not be counted by a path the ratchet can check). An entry goes when its last site and its definition go
  (SAF-002 to SAF-014; SAF-002 removed `unported!`, `go_panic_typed`,
  `go_repanic`, `resume_go_panic`, `go_recover` and `go_after_recover`, D-069;
  SAF-006 removed `panic_past_text`, D-075).

The list is curated. It grows when code starts using another panicking,
leaking or global-state API (see the review-only list below).
Index-precondition methods (`Vec::insert`, `Vec::remove`, `slice::swap`,
`String::insert`, ...) stay rejected even right after the check that would
make them safe, because no lint can see the check. The permitted spellings
rebuild through checked accessors: `get`, `get_mut`, `split_at_checked`,
`extend_from_slice`, `retain`, `str::get` and `push_str`. An algorithm that
needs in-place mutation for performance gets one audited helper module with
an exact exemption, by a recorded decision in the issue that first needs it.

## Ratchet

`scripts/safety-ratchet.sh check` (the work is in
`scripts/safety_ratchet.py`) counts the production panic surface and compares
it with `lints/ratchet.tsv`.

**What it counts.** The counting pass is `cargo clippy --lib --bins` on the
production crates (`submilli-tsc-core`, `-syntax`, `-binder`, `-program`,
`-checker` and the facade `submilli-tsc`: every workspace member but the
dev harness and the two generators, and none of them may depend on those) with
`CLIPPY_CONF_DIR=lints/production`, the restriction set and the three
`disallowed_*` lints at `--force-warn`, which no `allow` in the source can
lower (the crate roots still allow `clippy::all` and `clippy::pedantic`), and
the ordinary groups off on the command line. `#[cfg(test)]` code is not
compiled, so it is not counted; the dev harness (`submilli-tsc-conformance`)
and the generators under `tools/` are test infrastructure and not counted
either. The pass runs once per configuration, with fixed target triples so
every host counts the same code: `aarch64-apple-darwin`,
`aarch64-unknown-linux-musl` with every feature (the `test-support` code
the other crates' tests use, which is held to the same counts) and
`x86_64-pc-windows-msvc` (`rust-toolchain.toml` installs the three). Between
them they compile every platform and feature branch of the production
crates.

**Sites and files.** A site is the lint, its item (the path of a
`disallowed_*` hit, `-` otherwise) and the chain of spans from the hit to the
outermost macro call; a site that several configurations compile counts
once. The file of a site is that outermost call: the line someone wrote. So
a site in the body of a macro of the same crate counts in each file that
calls the macro, once per call, however many times a `$( ... )` repetition
expands it (rustc reports identical diagnostics once). Clippy does not lint the expansion of
another crate's macro, apart from the `disallowed_*` entries, so the
exported macros have an inventory of their own (below). A compile-time
assertion in the exempt form above counts nothing: only the `assert!` that
opens the `const _: () =` item, on a line that holds the item alone.

**Exported macros.** `lints/exported-macros.tsv` lists every
`#[macro_export]` macro of the production crates (four today) with its file,
a token count of the panic-capable operations in its body (casts, indexing
and slicing, arithmetic operators with compound assignment and unary minus,
`unwrap`/`expect`, the panic and assertion macros; comments, literals, `->`,
`=>` and the `*`, `+` or `?` closing a `$( ... )` repetition skipped; a
coarse count that may overcount, a deref for example) and a digest of the body. The count may
not rise against HEAD, a new exported macro starts at zero, and the file
must match: a changed digest is a body a reviewer reads, since no lint
checks it at its calls in other crates.

**`lints/ratchet.tsv`.** One row per file, lint and item with a nonzero
count (`file`, `lint`, `item`, `count`); a file missing from it is at zero.
`check` fails when:

- a count is above HEAD's copy of the file: no count may rise, and a file
  that is not in HEAD's tree starts at zero;
- the file raises a count of HEAD's copy;
- a count differs from the file in either direction (stale: run `update`);
- a module at zero lacks the graduation `deny`, or a file that had it at
  HEAD lost it (below);
- an allow-invalid path names no definition, a listed macro's body calls no
  listed function, or a production function returning `!` has no entry;
- git cannot read HEAD (only a path HEAD lacks counts as "no copy";
  before this file's first commit, the measure stands for HEAD's counts);
- the counting pass fails or prints anything it does not count: an unknown
  lint, an unresolvable configuration path or a compiler warning would make
  a count silently wrong.

`scripts/safety-ratchet.sh update` writes the measured counts, and writes
nothing when a count rose. A change that lowers counts runs `update` and
commits the lowered file with the code. `report` prints the totals per lint.

**Renames.** A file renamed as a whole keeps HEAD's counts and deny under
its new path when the rename is staged (`git mv`, or `git add` of both
paths, so `git diff -M HEAD` sees it); then `update` rewrites its rows. Code
moved from one file into another is a rise in the second: it must meet the
end state there, as new code does.

**Graduation.** A module whose whole subtree (the file and the files of its
child modules) is at zero carries, as its first inner attribute after the
module documentation, the graduation deny of the restriction set:

```rust
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
```

so the ordinary `clippy` stage rejects a new site at once. It must be one of
the inner attributes that open the file, before its first item (comments
and white space may come before and between them): a deny in a nested
module or in a comment does not count. The ratchet requires it on each
maximal such subtree: on the module whose subtree is at
zero and whose parent's is not (or which is a crate root). A crate root or a
`mod.rs` only graduates with its whole subtree, as its deny covers all of it.
A deny is never removed, even when an issue would make its module nonzero
again. Test code under a graduated module allows the test set above on its
`#[cfg(test)]` module. The two generated files at zero (`syntax_kind.rs`,
`diagnostics/catalog.rs`) get it from their generators.

**Self-test.** `scripts/safety-ratchet.sh selftest` copies
`lints/ratchet-fixture` into a git repository of its own (a crate with
counted sites, graduated modules, a directory module at zero with a child, a
`#[path]` module, a macro whose sites count at its calls and sites that only
one target compiles) and expects each of these to fail: an added `unwrap()`,
an `unwrap()` behind `#[allow(clippy::unwrap_used)]`, a lowered count left in
the file, a `fn` returning `!` without an entry, a site in a new file, a
graduated module without its deny, a deny removed since HEAD, a deny in a
comment or in an inner module, a site in a graduated module, a `mod.rs` or
`#[path]` module at zero without its deny, a count raised in the file, an
unknown lint, a third macro call, a site added to the Windows-only branch, a
rise under `update` (which must write nothing and report it once), a
directory that is not a git repository, a Go entry without a definition, a
Go entry that names a method, a listed macro that calls no listed function,
a site added to an exported macro, a new exported macro with a site, a
changed macro body left unwritten, and a `fn` returning `!` with a `;` in its
parameters, a raw name, a listed name in another file, or as a method. It
expects these to pass: the fixture as it is, a `fn ... -> !` inside a string
literal, `update` after a lowered count, and a staged rename, which keeps its
counts and is written by `update`. It also runs the counting pass
on the gate's `violations` fixture, which must count every `// gate:`
message, and on the `accepted` fixture, which must count nothing.

### Exemptions

`lints/exemptions.tsv` lists audited exemptions from the production lint
lists: one disallowed method in one file, its exact count, and the decision
that allows it. The ratchet does not count those sites, and it fails when a
file has more or fewer of them than the row says, when a row names another
lint, when a row has no decision, or when two rows name the same site. The self-test checks each of these.
HRD-003 turns each row into an `allow` with a reason on exactly that call.

The one exemption is the API's compile thread (D-091,
`crates/submilli-tsc/src/compile_thread.rs`): the one `catch_unwind` the
product keeps as a backstop (`AGENTS.md`) and the `Builder::stack_size` of
the thread a compile runs on (D-005, D-043).

## Crash corpus

`scripts/crash-corpus.py check` runs adversarial inputs through the release
CLI (`submilli-tsc check`, which compiles on one thread with
`program::COMPILE_STACK_BYTES` of stack) in a child process each, four at a
time, and compares the outcomes with `lints/known-crashes.tsv`.

**Shapes.** submilli-tsc2's adversarial shapes at its sizes (deep nesting,
long chains, large unions and literals, long tokens, odd characters and
literals, malformed regular expressions and templates, self-reference,
excluded syntax, an import cycle); the 2026-10-24 research note's scaling
series of the nested array literal and the optional chain (1,000 to 8,000);
SAF-003's 20,000-deep arrows, type literals and conditional types; and the
other bounds of SAF-003 (D-070): 100,000 nested regular-expression groups, a
20,000-deep JSDoc type, a 20,000-term `**` chain, and 200,000 `import` words
after a deep `import(` (the walk that a parse past its limit skips); and SAF-005's
member, call and `T[]` chains and a `||` condition (200,000 links each), which the
parser builds in loops and the binder's depth bound or work allowance stops, and the
other shapes of that allowance (a 50,000-case `switch`, 200,000 declarations of one
name, 3,000 conflicting ones, 100,000 pattern parameters, long qualified names in
type queries; D-072); and SAF-006's package.json `imports` that name
themselves, chain past the module resolution depth or fan out past the nested resolutions (also through a pattern beside thousands of keys, 300 directories deep, or into 2,000 `typesVersions` patterns), pattern targets whose names double or carry 20,000 stars or an array of 30,000 `exports` targets, 8,000 diagnostics below 512,000 blank lines, 20,000 `typesVersions` substitutions that each try all again, one resolution through the `node_modules` of 100 ancestors, a `typesVersions` table of 160,000 keys, 4,000 casings of one file name, a chain of 5,000 files
that import each other, and 300,000 diagnostics on one line (D-075); and SAF-016's
package.json value nested just below the JSON decoder's 10,000 levels (D-079). A
shape's `.json` files are not given as roots; the program reads them through
resolution. Since SAF-003 the deep
shapes end in the parser's nesting limit (`STC0002`), the chains in the binder's. Invalid UTF-8 goes in as raw bytes and lone surrogates both as escapes and as
a UTF-16 file, since the CLI reads files. A canary shape with one type
error must end `ok` and report TS2322, and a complete run must include it,
or the check fails: it proves the
run checked its input. `write DIR` writes the inputs to reproduce one. The
CLI is the release build in cargo's target directory (`cargo metadata`).

**Limits and outcomes.** Each child gets 40 s of CPU (`RLIMIT_CPU`), a
300 s wall guard and 2 GiB of resident memory (sampled while it runs, and
its rusage peak). The outcome is `ok` (exit 0 or 1 below the slow line),
`unread` (exit 0 or 1 with TS6053 or a TS5xxx option error: the CLI checked
nothing), `slow` (above the slow line, or killed at the CPU limit), `hang`
(killed by the wall guard), `memory`, `panic` (a panic
message on stderr, whatever the exit status: a caught panic is a failure),
`internal` (exit 3 without one), `stack-overflow`, `signal-N`,
`exit-N` or `unmeasured` (macOS could not read the child's counters). The
slow line is 50 G instructions retired on macOS (`proc_pid_rusage`, read
before the child is reaped), which a performance and an efficiency core
count alike (CPU time differs up to 5.7x between them); elsewhere it is 3 s
of CPU. It sits in the widest gap of the measured counts (normal shapes at
most 19.4 G, slow ones at least 134 G; work item SAF-001), 2.6x from both
sides. The 40 s cap only bounds the run's cost, and lets `class-chain` reach
its memory limit first even on an efficiency core. A shape above the line that
ended by itself is run again alone, twice at most (D-2119): what runs beside it
only adds to its CPU seconds.

**`lints/known-crashes.tsv`.** Every shape whose outcome is not `ok`, with its
outcome, a digest of its input and stable evidence. The list may only
shrink: a shape HEAD lists keeps its input (a changed digest fails) and must
still run (it leaves the list only by ending `ok`), and `check` fails on an
unlisted crash, on a listed shape that now ends normally (remove it in the
change that fixes it), on a changed outcome (`update` rewrites it), on a
line that HEAD's copy lacks, and on a shape that HEAD lists with a resource
outcome (`slow`, `memory`, `hang`) and that now crashes (any other outcome
but `ok`): that is worse, not a change of evidence. `update` writes nothing
for these. Any git failure but a missing HEAD copy stops the run. `selftest`
runs a stand-in CLI through every outcome under small limits, and checks
the slow line's rule and the comparison. The list is empty since HRD-002.

## Fixtures of the production gate

`lints/production/fixtures` holds submilli-tsc2's three self-test crates of
the forbidding gate (not workspace members, each with its own lock file):
`violations` has one violation per family, each marked
`// gate: <expected message>`; `suppression` allows forbidden lints and a lint
group away, which the forbidding gate must reject as hard errors;
`accepted` holds the exemption above and test-only assertions. Until HRD-003
the ratchet's self-test uses the first and the last; HRD-003 adds the
forbidding pass and its fixture checks to `scripts/check.sh`.

## Review-only panic surface

No lint or configuration catches these; reviewers do:

- a std `HashMap` or `HashSet` with its default `RandomState` made by
  `Default::default` (or `collect`), which no entry names, and an `IndexMap` or
  `IndexSet` with its default `RandomState` (`new`, `with_capacity`, `default`):
  use a keyed map (`KeyedHashMap`, `KeyedIndexMap`, D-080) or an Fx map;
- operator shifts (`<<`, `>>`) by an amount that can reach the bit width: use
  `checked_shl` / `checked_shr`;
- map indexing with the operator (`map[&key]` on `HashMap`, `BTreeMap`,
  `IndexMap`): use `get`;
- sorting with a comparator that is not a total order (`sort_by`,
  `sort_unstable_by`, `binary_search_by`, and an inconsistent `Ord` impl):
  the sort may panic; compare `Ord` keys, or floats with `total_cmp`;
- allocation failure and capacity overflow in general (`Vec::with_capacity`,
  `reserve`, `collect` of an unbounded iterator): bound sizes with the
  budgets before allocating;
- stack overflow from unbounded recursion: every recursive walk carries a
  depth budget or an explicit stack (`AGENTS.md`);
- panicking methods of std or third-party types and traits not listed in
  `lints/production/clippy.toml` (including methods of listed types): add
  them to the file when code starts using the API;
- `panic!` and friends inside a `macro_rules!` body are counted only as
  `disallowed_macros` hits, since `clippy::panic` skips macro expansions;
- the body of an exported macro: its calls in other crates are not linted,
  so read a body whose digest changes in `lints/exported-macros.tsv`;
- a site in a `$( ... )` repetition of a macro body counts once per call:
  adding arguments to an existing call adds sites without a rise;
- positional indexing of a type that is not a slice (`deque[i]` on a
  `VecDeque`, `map[i]` on an `IndexMap` or `IndexSet`): `indexing_slicing`
  covers slices and arrays only; use `get`;
- code that none of the ratchet's configurations compiles (for example
  under `cfg(not(debug_assertions))`, or a target family none of the three
  triples has): it is not counted.

If `arithmetic_side_effects` costs more than it catches after the first
checker issues, it is the first lint to demote, by a recorded decision in
`docs/plan.md`.
