# Lessons from submilli-tsc and submilli-tsc2 for the ts-rust strip-and-refactor plan

Research date: 2026-10-28. Read-only. No cargo runs.

Path shorthand used below:

- `tsc:` = `/Users/somdoron/git/submilli-tsc` (HEAD `dd07df3`, 143 commits, 2026-08-21 to 2026-10-22, PRT-003 uncommitted in the tree)
- `tsc2:` = `/Users/somdoron/git/submilli-tsc2` (HEAD `5dd7095`, 22 commits, 2026-10-24 to 2026-10-28, CHK-004 uncommitted in the tree)
- `ts-rust:` = `/Users/somdoron/git/ts-rust` (the fork base)

Method: read the files the brief lists; parsed all 109 `tsc:docs/review-attestations/*.toml`; joined them with `git log --numstat`; extracted round lines from every `tsc2:docs/work-items/*.md`; counted rows of `tsc2:docs/work-items/CHK-004-inventory.md`; counted panic and global-state patterns in `ts-rust:crates/ts_goport` with `rg`. Commit-to-commit durations include idle time and overlapping sessions; treat them as upper bounds.

## Key findings

1. **The cost driver was never lines of code. It was a missing oracle or a missing dependency closure.** tsc2 issues that had a full oracle and a complete closure closed in 1 round (BND-002, CHK-001, SYN-004). Issues that lacked either took 5 to 42 rounds: tsc STR-020 took 42, PRT-002 took 23 and STR-006 took 18 (on 1.5k lines), and tsc2 CHK-004 has taken 10+ rounds. A ts-rust fork starts with both: the Go baselines and a complete port.
2. **Both attempts stalled at the same place.** That place is member resolution, union and intersection property synthesis, and the relater and instantiation core around them. tsc PRT-003 is in `Review` after round 12, uncommitted. tsc2 CHK-004 is at round 10, uncommitted and re-planned (D-103). This code is one dense set of mutually recursive functions, so every issue boundary drawn through it produced "missing branch" majors one round at a time.
3. **tsc2's lint-based no-panic gate is the reusable asset.** It has 15 workspace deny lints, a production pass that forbids them, and a 498-line `clippy.toml` with 15 macros, 459 methods and 19 types. It self-tests on fixtures, and a source scan forbids suppressing the lints. tsc's approach failed to scale: 6 deny lints, 14 macros, manual inventories totalling 120 KB, and vendored oxc and stacker forks. The tsc2 gate cannot be turned on in ts-rust in one step. ts_goport has about 4,700 explicit panic sites, 97 `Box::leak`, 91 `thread_local!`, 224 global statics, 197 `catch_unwind`, about 3,100 `as` casts and about 1,850 `RefCell` uses. It needs a ratchet (§7.2).
4. **One `Budget` beat 34 `Limits` structs.** tsc2 has one `Budget` with `Bound` and `Counter`, a latched first exhaustion, and a `Fatal` type (`InternalError | LimitExceeded`) that maps onto the runtime's `CompilerFailure::{Limit, Internal}`. tsc had 34 separate `Limits` structs and about 20 error enums. Copy tsc2's design.
5. **Review ceremony had low yield on well-specified work.** tsc's 4-reviewer process with hash-bound attestations found zero findings on 14 of 16 config issues (FND-046 to FND-061), at about 2.4 h per issue. tsc's "config-light" variant ran FND-062 to FND-082 with one combined reviewer at about 1 h per issue. tsc2's 2 reviewers with no attestations was the better middle ground.
6. **Round caps caused stops, not quality.** tsc2 started with a cap of 3 rounds, raised it to 7 (D-066) and then removed it. SYN-005 stopped twice as `Blocked` at the cap (D-065, D-071). CHK-003 stopped with only literal widening done (D-091). What fixed these stops was the "Completion and stopping rule" and the decision policy: the agent decides and records the decision, and round counts are never blockers.
7. **The agents "improving on Go" was a recurring failure.** Examples are invented formatting, a tree index instead of a linear search, approximate case folding, and replacement state machines. This caused the SYN-001 to SYN-003 audit (D-077, SYN-006) and the four-adaptation-categories rule (D-073). In a fork the same risk shows up as refactors that "clean up" Go-shaped code. Keep D-073 as the refactor boundary.
8. **Documentation grew too fast.** tsc2's `decisions.md` reached 134 KB in 4 days, and D-102 alone is about 175 lines. CHK-003's work item is 99 KB. The CHK-004 inventory is 218 KB with about 1,100 rows. The rule "current state, not narrative" (commit `5dd7095`) came late. Cap record sizes from the start.

---

## 1. No-panic and memory-safety enforcement

### 1.1 What each attempt enforced

| Mechanism | tsc | tsc2 |
|---|---|---|
| `unsafe_code` | `forbid` (workspace) | `forbid` (workspace; no exception by decision, D-076) |
| Workspace clippy deny | 6 lints | 15 lints |
| Production pass | `scripts/check-no-panic.sh`: `--lib --bins`, `CLIPPY_CONF_DIR=policy/no-panic`, `-D warnings -D disallowed_macros -D disallowed_methods` | `scripts/check.sh` `production_clippy`: `--lib --bins --all-features`; every workspace deny becomes `-F`; `-D warnings`, `-D disallowed_macros`, `-F disallowed_methods`, `-F disallowed_types`; `CLIPPY_CONF_DIR=lints/production`; any `^warning` line fails the run |
| Production config | 14 macros and 1 method (`std::env::args`) | 15 macros, 459 methods, 19 types, each with a reason and a replacement |
| Implicit panics (indexing, arithmetic, casts) | Manual audit: `docs/no-panic/compiler.md` (76 KB), `parser.md`, `runtime.md`, `tooling.md`, `closure.md` | Lints: `indexing_slicing`, `arithmetic_side_effects`, `string_slice` and the 4 lossy-cast lints, plus a review-only list (`lints/README.md`) |
| Gate self-test | Python compile probes (`scripts/tests/test_no_panic.py`) | Three fixture crates (`lints/production/fixtures/{violations,suppression,accepted}`) with `// gate: <message>` markers, checked by `check_gate_fixture(s)` and `check_accepted_fixture` in `check.sh` |
| Source scan | — | `crates/conformance/tests/workspace_policy.rs` (668 lines). It keeps the lint table and `lints/README.md` in sync, checks that every member inherits the workspace lints, checks crate layering, checks that `check.sh` runs every gate and that the production gate is active, and rejects any mention of `disallowed_macros` except the compile-time assertion form. It also rejects every `cfg` other than `#[cfg(test)]` and positive `feature`, as well as `cfg_attr`, `include!` and `#[path]`. `HashMap`, `HashSet` and `RandomState` may appear only in `core/src/hashing.rs`. It also checks that the toolchain and reference pins match. |
| Dependency closure | `policy/no-panic/runtime-dependencies.json` (exact packages, edges and features) and `scripts/check-runtime-dependencies.py` (`cargo metadata --locked --offline`, with `--write`) | None. The tree takes a path dependency on `submilli-engine`, giving a 365-package `Cargo.lock`. Internal layering only. |
| Forks | `third-party/oxc_*` (174k lines, patched for fallible allocation) and `third-party/stacker` (`try_grow`), each with `verify.py` (rebuild from registry plus `LOCAL.patch`) and `quality.py` | None |
| Platforms | CI matrix of ubuntu and macos (`scripts/run-no-panic-ci.sh`). Windows was deferred and its issue is `Blocked` (NPN-007). | One host. The gate forbids non-test `cfg` so that no code is hidden. |
| Fuzzing | Only a 512-case property test (`crates/submilli-tsc-syntax/tests/no_panic_properties.rs`). QLT-001 ("fuzz") stayed `Ready`. | An in-tree, stable-toolchain fuzzer that runs 30 s in every `check.sh` (D-080), an adversarial corpus with pin-derived expectations (D-079), and a corpus budget pass |

### 1.2 Exact lint sets

**tsc workspace** (`tsc:Cargo.toml`): `[workspace.lints.rust] unsafe_code = "forbid"`. `[workspace.lints.clippy]` sets `dbg_macro`, `expect_used`, `panic`, `todo`, `unimplemented` and `unwrap_used` to `deny`.

**tsc production** (`tsc:policy/no-panic/clippy.toml`): `disallowed-macros` lists `std::print`, `println`, `eprint`, `eprintln`, `assert`, `assert_eq`, `assert_ne`, `debug_assert`, `debug_assert_eq`, `debug_assert_ne`, `panic`, `todo`, `unimplemented` and `unreachable`. `disallowed-methods` lists only `std::env::args`. Only the forks (`quality.py`) denied `indexing_slicing` and arithmetic.

**tsc2 workspace** (`tsc2:Cargo.toml`, mirrored in `lints/README.md`): `unsafe_code = "forbid"`. `[workspace.lints.clippy]` sets `unwrap_used`, `expect_used`, `panic`, `unreachable`, `todo`, `unimplemented`, `indexing_slicing`, `arithmetic_side_effects`, `dbg_macro`, `exit`, `string_slice`, `cast_possible_truncation`, `cast_possible_wrap`, `cast_sign_loss` and `cast_precision_loss` to `deny`. D-015 added `string_slice` and the 4 cast lints after FND-001 rounds 1 and 2.

**tsc2 production** (`tsc2:lints/production/clippy.toml`, 498 lines):

- **Macros:** the print family, the assert family, `panic`, `todo`, `unimplemented`, `unreachable` and `thread_local`.
- **Methods (459), by family:**
  - `process::exit` and `abort`, `env::args` and `env::vars`.
  - Index-precondition methods, banned even after a bounds check (D-017): `Vec::{remove, insert, swap_remove, drain, split_off, extend_from_within, splice}`, `slice::{swap, split_at(_mut), copy_from_slice, clone_from_slice, swap_with_slice, chunks*, rchunks*, windows, rotate_*, copy_within, select_nth_unstable*, repeat}`, `str::{split_at(_mut), repeat}`, `String::{remove, insert, insert_str, drain, split_off, truncate, replace_range, extend_from_within}`, `VecDeque::{insert, swap, rotate_*, drain, split_off, range(_mut)}` and `BTreeMap/BTreeSet::range`.
  - Calls that panic on an argument: `Index::index`, `IndexMut::index_mut`, `char::{from_digit, to_digit, is_digit, encode_utf8, encode_utf16}`, `*::from_str_radix`, `Ord::clamp`, `f32/f64::clamp`, `Duration::from_secs_f32/f64`, `Iterator::{step_by, sum, product}`.
  - For every integer width: `pow`, `abs`, `div_ceil`, `div_euclid`, `rem_euclid`, `ilog*`, `isqrt`, `next_power_of_two`, `next_multiple_of`, `wrapping_div/rem*`, `overflowing_div/rem*`, `saturating_div`, the `strict_*` family, and explicit operator-trait calls (`Add::add`, `Sub::sub`, `Mul::mul`, `Div::div`, `Rem::rem`, `Neg::neg`, `Shl::shl`, `Shr::shr` and their `*Assign` forms).
  - `RefCell::{borrow, borrow_mut}`.
  - Leaks: `Box::leak`, `Vec::leak`, `String::leak`, `mem::forget`, `Box::into_raw`, `ManuallyDrop::new`.
  - Unwinding: `catch_unwind`, `resume_unwind`, `panic_any`, `handle_alloc_error`.
  - Stack: `thread::Builder::stack_size`.
  - Threads: `thread::spawn` and `thread::Scope::spawn`. Use `Builder::spawn{,_scoped}` instead.
- **Types (19):** `hash::RandomState`, `sync::{Mutex, RwLock, OnceLock, LazyLock, Once}`, and every `sync::atomic::Atomic*` including `AtomicPtr`.
- **Review-only remainder** (`lints/README.md` §"Review-only panic surface"): `<<` and `>>` by a shift amount that can reach the bit width; operator indexing of maps; sorts with a comparator that is not a total order; allocation and capacity overflow (bound sizes with budgets before allocating); unbounded recursion; panicking APIs not yet listed (add them when a crate starts using one).
- **Escape hatch:** `arithmetic_side_effects` is "the first lint to demote, by a recorded decision" if it costs more than it catches.

### 1.3 Production versus test split

- **tsc:** workspace lints applied to all targets. The production macro and method gate compiled only `--lib --bins`, so test assertions stayed available. A compile-time assertion used `#[expect(clippy::disallowed_macros, reason = ...)]` on the const item.
- **tsc2:** test modules and integration tests may start with exactly `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::string_slice, clippy::panic, clippy::arithmetic_side_effects)]`. Production modules may not allow any of these. The only production suppression allowed is exactly:
  ```rust
  #[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
  const _: () = assert!(...);
  ```
  It uses `allow`, not `expect`, because the all-targets pass runs without the production config. Production source means everything under `crates/` except `crates/<member>/tests`, enforced by `workspace_policy.rs`. The production pass uses `--all-features` and the scan bans non-test `cfg`, so no code escapes every lint pass.

### 1.4 Dependency closure checks

Only tsc had them, and they were expensive.

- `check-runtime-dependencies.py` rejects any unreviewed change to the normal-dependency graph: package name, version and source, edges, and resolved features. Its inventory is `policy/no-panic/runtime-dependencies.json` (schema 2).
- `check-no-panic-closure.py` (170 lines) checks that `.github/workflows/ci.yml` still runs the required lane on the required runners and that the evidence files exist (`policy/no-panic/closure.json`).
- `fetch-no-panic-dependencies.py` and `run-no-panic-ci.sh` materialize pristine registry sources so that `verify.py` can rebuild each fork exactly.
- `third-party/verify-oxc-runtime.py` and `oxc-runtime.patch` do the same for the oxc fork.

tsc2 dropped all of this and still added `submilli-engine` (365 crates in the lock) as a dependency. No one audits that dependency's panic surface. The gap matters only if the runtime crate is called on the compile path. INT-001 does call it, through `PackageScope` validation and clone (D-099).

### 1.5 Audit scripts

| Script (tsc) | Purpose | Verdict for the fork |
|---|---|---|
| `scripts/check-no-panic.sh` | production macro gate, plus fork quality, dependency inventory, adapter audit and closure | Superseded by tsc2 `check.sh` `production_clippy` |
| `scripts/check-no-panic-closure.py` | CI-wiring and evidence-file validator | Drop |
| `scripts/check-audit-no-panic.py` | compiles the oracle adapters (tooling) under the panic policy | Drop (tooling is outside the guarantee) |
| `scripts/fetch-no-panic-dependencies.py`, `run-no-panic-ci.sh` | fetch pinned graphs for fork verification | Drop (no forks) |
| `scripts/check-runtime-dependencies.py` and its JSON | dependency closure lock | Adapt (§7) |
| `scripts/check-port-provenance.py` (179 lines) | checks the `Ported from typescript-go <path>:<fn> @ <commit>` grammar against the lock | Optional. ts-rust already carries `// Port of typescript-go internal/checker/relater.go lines …`, about 3,300 such references in `src/checker`. |
| `scripts/check-test-skips.py` (39 lines) | fails on any `#[ignore]`, via `cargo test -- --ignored --list` | Copy (ts_goport has 7 `#[ignore]`) |
| `scripts/tests/*.py` (962 lines) | unit tests for the scripts above and the loop | Keep only the loop test (§7) |

### 1.6 Fuzzing

**tsc2 D-080.** An in-tree fuzzer in `crates/conformance/src/fuzz`, chosen because `cargo fuzz` needs nightly and libFuzzer.

- **Target:** `front_end::exercise`.
- **Parsing properties:** parse as script, module and declaration file; parse twice and compare dumps and diagnostics, so that keyed hashing exposes iteration-order leaks; parent links and node ranges are nested and ordered; diagnostic spans fall on character boundaries.
- **Output properties:** rendering succeeds; doc comments parse; a regex recovery charge only occurs with a syntax error; the profile gate with every feature only removes diagnostics.
- **Inputs:** deterministic from (seed, iteration). Committed seeds are followed by token soups, deep nesting, and mutations on character boundaries, up to 32 KiB.
- **Isolation:** worker processes with `RUST_MIN_STACK=1.5 MiB`, 60 s per input and 2 GiB RSS sampled every 500 ms. A finding writes a replay file and command.
- **Gate:** `fuzz --seconds 30` with a fixed seed in `check.sh`. It found the unterminated `/**` bug in 0.3 s. Two 300 s runs (about 650k inputs each) were clean.

**tsc2 D-079.** A generated adversarial corpus in `crates/conformance/src/adversarial.rs`:

- **Shapes:** nesting 20k, 8k and 5k deep; a 50k-term chain; a 20k-member union; a 3k-step narrowing chain; 100k object keys; a 3k-class chain; a 1 MiB identifier; a 2 MiB string; NUL, BOM and lone surrogates; malformed regexes and templates; huge numbers.
- **Expectations:** derived from the release `typescript@7.1.0-beta` into `adversarial-expectations.tsv`. A shape past one of our bounds expects that bound, as `strict-divergence:*-limits`.
- **Results:** it found 2 places where the pin itself does quadratic work (`addAntecedent` on `&&`, `||` and `?.` chains), now bounded by `MAX_BINDING_WORK`.

### 1.7 Budgets and limits

| | tsc | tsc2 (`crates/core/src/budget.rs`, `failure.rs`) |
|---|---|---|
| Shape | 34 per-module `Limits` structs, plus `ParseLimits`, `HirLimits`, `TypeLimits`, `RelationLimits`, `CheckingLimits`, `BindingLimits`, `ProgramLimits`, `ProjectLimits`, `LoweringLimits`, `ScanLimits` and `RenderLimits`, and a `DiagnosticBudget` | One `Budget` per program. `Bound` (17 measured sizes or depths, checked with the level about to be added) and `Counter` (4 cumulative allowances, charged). The first exhaustion latches: every later `check` or `charge` fails, and `checkpoint()` reports it at phase stops. |
| Values | Locally chosen | The runtime's front-end limits under their runtime names and values (D-020), for example `MAX_SYNTAX_HEIGHT 256`, `MAX_TYPE_RESOLUTION_DEPTH 256`, `MAX_TYPE_NODES 2^16`, `MAX_TYPE_DEPTH 512` and `MAX_TYPE_WORK 2^24`. They "may be tightened, never loosened". The repository's own bounds each have a decision: `MAX_REGEXP_NESTING 256`, `MAX_BIGINT_LITERAL_BITS 2^16` and `MAX_REGEXP_RECOVERY_BYTES 2^26` (D-036); `MAX_PARSER_NESTING 384` (D-042); `MAX_PARSER_REREAD_FACTOR 64` (D-048); `MAX_DOC_COMMENT_WORK 2^28` (D-075); `MAX_PARSER_DIAGNOSTIC_WORK 2^26`; `MAX_BINDING_WORK 2^26` and `MAX_BINDING_NESTING 128` (D-077); `MAX_BINDING_DIAGNOSTIC_BYTES 2^24` (D-084). |
| Failure type | Many error enums (`InternalCompilerError`, `HostError`, `Diagnostic*Error` and others) | `Fatal = InternalError \| LimitExceeded`. `LimitReason` is one of `Bound`, `Counter`, `ArenaCapacity`, `Allocation`, `SourceLength`, `FileCount` or `SourceAllocation`. At the per-program boundary this becomes the runtime's `CompilerFailure::Limit { stage, span, message, help }` or `CompilerFailure::Internal { stage, span, message }`. It is reported as one diagnostic (`STC0002` for a limit, `STC0001` for an internal failure), the program is marked not executable, and nothing partial is published. |
| Rules | Performance evidence is scaling-style: bounded growth ratios between doubled inputs; exact "N fits" tests are not evidence (decided 2026-10-15). | "Choose each bound once, from the pin's own limits where it has one, and apply it at the recursion's shared entry." A second stack-overflow finding means the bound or the structure is wrong. A bound that rejects a program the pin accepts in the corpus needs a decision with measured frame sizes. |

### 1.8 Stack depth

- **tsc:** a maintained `stacker` fork with fallible `try_grow` and `try_remaining_stack`, built on `psm` stack switching around the oxc parser. Stack errors became `StackBytes` poison. Owned code used explicit stacks and bounded recursion, and the performance reviewer checked a 256 KiB thread.
- **tsc2:** forbids changing stack size (`Builder::stack_size` is disallowed, and `catch_unwind` and bigger stacks "do not satisfy" the rule). Every recursion gets a depth budget measured at the supported stack: `MAX_PARSER_NESTING 384` at a 1.5 MiB `RUST_MIN_STACK` in the fuzzer and corpus pass. An explicit stack is allowed only if its frames keep the source calls and returns. Examples: D-095 counts nested declaration query frames against `TypeResolutionDepth` after a 300-alias chain overflowed the test stack; D-102 adds a 32-level member-query bound.
- **ts-rust:** has 55 `stack_size` or `stacker` uses. The research note says ts-rust converted the deep recursions to work stacks in R223, while tsrs runs on 512 MB stacks.

### 1.9 Fallible allocation

- **tsc:** reserve fallibly before every recoverable growth (`try_reserve`, `try_reserve_exact`); fallible arena creation in the patched oxc allocator, with a check that parsing added no chunk; `DiagnosticBudget` charges retained bytes including vector and string capacity. The global allocator's abort-on-OOM is a trusted assumption (`closure.md`).
- **tsc2:** `try_reserve` appears only in core: arena, side tables, diagnostics, line index, rendering, source and UTF-16. Everywhere else the rule is "bound sizes with the budgets before allocating", and it is review-only. `LimitReason::Allocation` exists for the core paths. The harness bounds each worker at 2 GiB RSS (D-032).
- **Lesson:** tsc's per-site fallible allocation cost a manual audit and a fork. tsc2's "budget first, reserve only in core containers" kept the gate mechanical. Use tsc2's approach.

### 1.10 Keyed hash maps (D-053, D-077)

- **D-053 (SYN-002):** maps keyed by source-derived data use std's keyed SipHash `HashMap`, because Fx lets a source file choose colliding keys. `FxHashMap` is allowed for compiler-made ID keys. The decision accepted std's `RandomState` panic surface (the `getrandom` read can panic on Linux).
- **D-077 (SYN-006) supersedes it.** `core/src/hashing.rs` defines `KeyedState`: explicitly owned SipHash-1-3 keys with no `Default`. `KeyedState::new()` returns `Result<_, InternalError>` and reads `getrandom` 0.2.17 with `linux_disable_fallback`, which uses a direct syscall on Linux and `getentropy` on macOS. `KeyedHashMap<K, V>` and `KeyedHashSet<K>` are type aliases over it. A clone shares keys, so later phases reuse a file's parse state. There is no predictable fallback and no global key.
- **Enforcement:** `porting-rules.md` maps every Go `map` to `KeyedHashMap`. The production gate bans `RandomState`. `workspace_policy.rs` reserves `HashMap`, `HashSet` and `RandomState` to `hashing.rs`, which also catches implicit `Default`, `From` and `collect` construction.
- **For ts-rust:** ts_goport has about 2,083 Fx uses and about 1,449 std `HashMap<` or `HashSet<` uses. Switching every map is a large change. D-053's split is the pragmatic target: Fx for ID keys, `KeyedHashMap` for keys derived from source text. D-077's fallible entropy and the source scan carry over unchanged.

### 1.11 The size of the problem in ts-rust

Counts are `rg` over `ts-rust:crates/ts_goport/src` and `parts`, before any strip. They are approximate and textual: indexing and arithmetic cannot be counted this way.

| Pattern | Count |
|---|---|
| `.unwrap()` / `.expect(` / `panic!` / `unreachable!` | 1,382 / 1,983 / 1,288 / 84 |
| `Box::leak` / `thread_local!` / `static … (Lazy\|OnceLock\|Mutex\|RwLock\|LazyLock)` | 97 / 91 / 224 |
| `catch_unwind` (Go panic and recover emulation, `src/gopanic.rs`) | 197 |
| `stack_size` / `stacker` | 55 |
| `RefCell` / `.borrow()` and `.borrow_mut()` | 1,844 / 3,200 |
| `Mutex<` and `RwLock<` / `Atomic*` / thread `spawn` | 207 / 274 / 179 |
| `as usize\|u32\|i32\|u16\|u8` casts | about 3,100 |
| `FxHash*` / std `HashMap<` and `HashSet<` | about 2,083 / about 1,449 |

ts-rust already sets `unsafe_code = "forbid"` (except `ts_wasm`, which uses `deny`). Its clippy level is `all` and `pedantic` at `warn`, with nothing at `deny`. ts_goport is 1,186 files and about 872k lines.

### 1.12 Reuse in a new repository

| File | Reuse | What to change |
|---|---|---|
| `tsc2:lints/production/clippy.toml` | As-is as the target list | Ban the sync types and thread spawns only outside one audited module, so the checker can keep using threads, or record a decision that the product compiles single-threaded (the tsc2 default). Add ts-rust-specific APIs as you meet them. |
| `tsc2:lints/production/fixtures/{violations,suppression,accepted}` | As-is | Update `Cargo.lock`s; add a fixture for each new family |
| `tsc2:lints/README.md` | Adapt | Add a "Ratchet" section (§7.2). Keep the review-only list. |
| `tsc2:scripts/check.sh` functions `deny_lints`, `production_clippy`, `check_gate_fixture(s)`, `check_accepted_fixture` and `gate` | Copy the functions | Call through `scripts/run-cargo-capped.sh`; in ratchet mode, run the production pass with `-W` and JSON output (§7.2) |
| `tsc2:crates/conformance/tests/workspace_policy.rs` | Adapt (668 lines) | New crate names and layering table. Keep the suppression, `cfg` and `include!` scan and the hash-storage scan. Point the pin checks at the fork's `UPSTREAM.json`. |
| `tsc2:crates/core/src/hashing.rs` (and tests) | As-is | Add `siphasher` and `getrandom = { version = "=0.2.17", features = ["linux_disable_fallback"] }` |
| `tsc2:crates/core/src/budget.rs`, `failure.rs`, `compile_error.rs` | Adapt | Keep `Bound` and `Counter` and the latch; replace the parser-specific bounds with values measured on ts-rust's parser and checker; keep the runtime projection |
| `tsc2:crates/conformance/src/fuzz/*`, `fuzz-seeds/`, `adversarial.rs`, `adversarial-expectations.tsv` | Adapt | Retarget `exercise` to the ts-rust front end; keep the worker, supervisor and replay design |
| `tsc:scripts/check-test-skips.py` | As-is | — |
| `tsc:scripts/check-runtime-dependencies.py` and `policy/no-panic/runtime-dependencies.json` | Adapt | Restrict it to the compiler crate's normal dependencies; regenerate with `--write` |
| `tsc:docs/no-panic/*.md`, `third-party/*`, `check-no-panic-closure.py`, `check-audit-no-panic.py`, `fetch-no-panic-dependencies.py`, `run-no-panic-ci.sh` | Drop | — |

---

## 2. Workflow

### 2.1 Skill steps compared

| Step | tsc `implement-roadmap-issue` (284 lines) | tsc2 `implement-plan-issue` (206 lines) |
|---|---|---|
| Select | First `Ready` issue, plus a port-program sequencing rule (MAINT-007), plus generated-child dependency clauses | First `Ready` issue in table order, or the issue the user named |
| Base | Clean HEAD, recorded review base. FND-001 used a pre-Git snapshot manifest hash. | Clean HEAD for new work; a resumed issue keeps its uncommitted tree and original base |
| Size | "Split work that cannot stay focused" | Size the Go closure before starting: re-plan if it is over about 2,000 Go lines or reaches functions a later issue owns (added at CHK-004 round 10) |
| Plan | Boundaries, port map, conformance cases, diagnostics (fix intent, lifted facts, source window), typed AST, risks, performance domains from a closed list, verification commands | Port map with source functions, Rust references and the four adaptation categories; state contracts; branch inventory per function (`ported`, `deleted:<x>`, `gated:<diag>`, `deferred:<owner>`) |
| Red evidence | Port the smallest exact upstream test and record the failing command | Same, from pin baselines or a profile rule |
| Implement | Port the structure and decision order; one provenance comment per unit | Translate the function from tsrs or ts-rust, check every branch against Go, change only what the four categories require; "no stand-ins" |
| Gates | fmt, test, clippy, `check-no-panic.sh`, provenance, `cargo policy validate` | `scripts/check.sh [--conformance]`, then walk the whole inventory before `Review` |
| Review | At least 3 reviewers in parallel (correctness, architecture, conformance), plus performance on listed domains, given a hash-bound read-only export bundle | 2 reviewers in parallel (fidelity, rust), plus performance when the row carries `perf`, given the plain diff |
| Finish | Set `Done`, promote dependents, rerun validators in `review-candidate` mode, every reviewer confirms the final hash, write the attestation TOML, commit, `cargo policy historical` | Set `Done`, promote dependents, record the review summary in the work item, run `check.sh`, commit `<ID>: <title>` |

### 2.2 Reviewer roles and templates

- **tsc** (`tsc:.agents/skills/implement-roadmap-issue/reviewers/`):
  - `correctness.md`: rule fidelity, soundness, recovery, limits, typed-AST and validator agreement, and whether an LLM could fix the error in one shot from the diagnostic.
  - `architecture.md`: layering, no-panic, side tables, port shape, provenance, clean code.
  - `conformance.md`: provenance and licences, credibility of the red evidence, oracle-derived expectations, missing cases, classification integrity.
  - `performance.md`: stack on a 256 KiB thread, uncharged superlinear work, caches, doubling ratios.
  - `light-fix-check.md`: ends with `confirmed: <hash>`.
  - Placeholders include `{{BUNDLE_DIR}}`, `{{CHANGE_HASH}}`, `{{TREE_HASH}}` and `{{ORACLE_TREE}}`, and every template forbids opening the issue's attestation paths.
- **tsc2** (`tsc2:.agents/skills/implement-plan-issue/reviewers/`):
  - `fidelity.md`, checked in this order: I. the branch inventory, function by function, with stand-in detection; 0. design fidelity within the four categories; 1. port fidelity (deviation, hook, recording, decision-policy compliance); 2. soundness and recovery; 3. panic surface and limits, by writing adversarial programs; 4. evidence; 5. diagnostics usefulness.
  - `rust.md`: the adaptation boundary, Go-isms, ownership and boundaries, panic and unsafe, provenance, clean code.
  - `performance.md`: the pin's caches and limits are present, doubling ratios, no allocation in hot paths.
  - `fix-check.md`: the same reviewers check the fix diff and confirm that the inventory rows were updated.
  - Placeholders: `ISSUE_ID`, `TITLE`, `ROUND`, `BASE_COMMIT`, `DIFF_PATH`, `SCRATCH_DIR`, `REFS_DIR`, `PORT_MAP`, `FOCUS`, `ROUND_CHANGES`, plus `PERSPECTIVE`, `FIX_DIFF_PATH` and `OWN_FINDINGS` for the fix check.
- **Shared rules:** reviewers are read-only and work in their own scratch directory; they never see another reviewer's findings; a pre-existing defect goes to `docs/issues.md`; a disputed finding returns to its reviewer with evidence and closes only when withdrawn or fixed.

### 2.3 Round rules and how they changed

- **tsc:** a pass with any major finding is followed by a fresh full pass. A pass with only minor findings is fixed and closed with a light fix check. Final confirmation needs every reviewer on the exact candidate hash. There was no cap. Major means: unsound acceptance, a `check()` error or panic, a regression, an unrecorded divergence that changes acceptance, a missing gate or test, or a layering violation.
- **tsc2:** the same major and minor rules, plus three more majors: a design change outside the four categories, a stand-in, and an inventory gap. The cap changed three times:
  - The scaffold (`ded6513`) set "At most three full rounds; after that the issue is `Blocked`".
  - SYN-005 hit the cap (D-065). The user raised it to 7 (D-066, commit `785369f`). SYN-005 hit 7 (D-071), and SYN-002 needed operator-authorized rounds 4 and 5.
  - CHK-003 stopped with only literal widening implemented (D-091). Commit `fb06aad` then removed the cap ("There is no automatic review-round cutoff") and added the Completion and stopping rule.
  - CHK-004 round 10 (`5dd7095`) added that after a major fidelity finding the whole inventory is walked again, and that after a second stack or limit finding the bound is fixed at its shared entry.

### 2.4 Decision policy

- **tsc:** "If the issue requires an undocumented product-scope or architecture change, pause implementation and surface that decision." Blocking for user decisions was normal. AGENTS.md accumulated notes such as "the user has authorized this split, so do not request approval for it again" (FND-016 and MAINT-007), which shows the cost of asking.
- **tsc2** (AGENTS.md "Decision policy"): "The agent decides; it does not ask the operator." The rules apply in order:
  1. Record everything: a decision goes to `docs/decisions.md` (date, issue, question, choice, rule, reverse-by); a divergence goes to `docs/typescript-differences.md` with a classification row and a test.
  2. Prefer TypeScript compatibility.
  3. Prefer soundness where TypeScript is unsound.
  4. Fix now rather than defer.
  5. If you defer, name the owner issue and the condition.

  Even a profile change is decided by the agent and called out in the report. In practice this worked: 103 decisions in 4 days and no question-driven stops. The decisions that were reversed (D-049 to D-077, D-053 to D-077, D-063 and D-064 to D-074) were found by audits, which is exactly what rule 1 is for.
- **ts-rust AGENTS.md** goes further: in goal mode, AskUserQuestion is denied by a hook and decisions are recorded with `scripts/state record note`.

### 2.5 Stop and blocker rules

- **tsc:** `Blocked` was allowed for "external decision/evidence required" or "reviewers unavailable". Work was preserved. Parked issues did not occupy the slot.
- **tsc2** (Completion and stopping rule): an implementation request authorizes the whole issue. None of these is a reason to stop: a partial slice, green tests on a subset, review-round count, elapsed time, size, compaction, or a judgment call. "Missing code is work to implement, not a blocker." A real blocker is an external prerequisite that cannot be obtained, such as a missing pinned artifact, a broken toolchain or denied access. Recording it needs the failed prerequisite, the evidence, the remedies tried, and the external action needed. Acceptance must not shrink, and work must not move to another issue to "finish". The exception: moving a dependency into an earlier prerequisite under "Size before starting" is a recorded re-plan.
- **Side effect:** with no cap and an absorbing re-plan, CHK-004 has no exit except "zero gaps". The loop script also stops on any `In progress` row, so a long issue blocks the loop until a human resumes it.

### 2.6 Loop scripts: tsc versus tsc2

| | `tsc:scripts/implement-roadmap-issue-loop.sh` (193 lines) | `tsc2:scripts/implement-plan-issue-loop.sh` (311 lines) |
|---|---|---|
| Defaults | codex, `--max 10`, effort medium | claude, `--max 5`, effort high |
| Permissions | codex `--approve-for-me` or `ROADMAP_CODEX_SANDBOX`; claude `--permission-mode auto` (`ROADMAP_CLAUDE_PERMISSION_MODE`) | One `-p` flag. Codex `auto` maps to `--approve-for-me` plus writable roots for `.git` and `CARGO_HOME`. |
| Output | Text, `tee` to a log | stream-json (claude) or `--json` (codex), rendered by jq filters into one line per tool call, including subagent calls |
| Long sessions | Nothing | Heartbeat every 5 min with idle minutes, changed paths and the last call of each active subagent (read from `~/.claude/projects/<proj>/<session>/subagents/*.jsonl`). A STALL warning after 20 min of no activity (it never kills). `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0`, so headless Claude waits for its background reviewers instead of killing them after 10 min. |
| Preconditions | Clean tree, lock directory in `.git`, skill exists, Claude command exists | Same, plus `jq` |
| Selection | First `Ready`; fails if any `In`/`Review` row exists | Same |
| Prompt | "Implement exactly `<ID>`… The last line must be `ROADMAP-ISSUE-STATUS: done\|blocked <ID>`" | Same contract (`PLAN-ISSUE-STATUS`), plus the completion-rule sentences ("Missing code, review findings, elapsed time and context compaction are remaining work, not blockers…") |
| After the session | Status line; clean tree; HEAD advanced and descends from the previous HEAD; row is `Done`; then `cargo policy historical <ID>` and `cargo policy validate` | Status line; clean tree; HEAD advanced and a descendant; row is `Done`; work item exists; `scripts/check.sh` |
| Tests | `scripts/tests/test_roadmap_loop.py` (259 lines): mock codex and claude CLIs in temporary git repos, covering done, blocked, exit, no-progress and false-done | None |
| Exit codes | 0 complete or limit, 2 bad arguments, 3 blocked or no progress | Same |

### 2.7 Review cost data

**tsc, all 109 attestations** (`full_review_rounds` and `resolved_actionable_findings`):

| Area | Issues | Rounds: avg / median / max | Findings: avg / median / max | Single-round issues |
|---|---|---|---|---|
| FND | 75 | 1.9 / 1 / 16 (FND-001) | 2.5 / 0 / 75 (FND-001) | 50 |
| KRN | 14 | 3.0 / 3 / 6 (KRN-007) | 3.4 / 2.5 / 13 (KRN-009) | 3 |
| MAINT | 7 | 2.4 / 2 / 7 (MAINT-006) | 12.7 / 1 / 46 (MAINT-006) | 3 |
| NPN | 6 | 2.7 / 2 / 5 | 6.8 / 3.5 / 23 (NPN-005) | 2 |
| STR | 5 | 14.4 / 5 / 42 (STR-020) | 68.6 / 57 / 172 | 0 |
| PRT | 2 | 17.5 / – / 23 (PRT-002) | 227.5 / – / 231 (PRT-001) | 0 |

- **Distribution of full rounds** across the 109: 1 round in 58, 2 in 25, 3 in 7, 4 in 3, 5 in 6, 6 in 1, 7 in 2, and one each at 10, 11, 12, 16, 18, 23 and 42. Results: 104 `no-findings`, 5 `minor-findings-fixed`.
- **Not in the table:** the 22 config-light issues (FND-062 to FND-083, one combined reviewer, no attestation), and PRT-003, which is in `Review` at round 12 and uncommitted.

**tsc, size against rounds** (Rust lines added in the issue commit):

| Issue | Rust lines added | Rounds | Findings |
|---|---|---|---|
| KRN-001, KRN-006, KRN-012 | 650–850 | 1 | 0 |
| KRN-003, KRN-008, KRN-015 | 1.4–2.4k | 2 | 1 |
| KRN-004, KRN-005, KRN-002 | 1.0–3.4k | 3 | 2–5 |
| KRN-009, KRN-010, KRN-007 | 1.9–4.2k | 5–6 | 6–13 |
| STR-006 (deferred overload diagnostic) | 1.5k | 18 | 71 |
| STR-007 | 5.1k | 3 | 36 |
| STR-021 | 1.8k | 5 | 57 |
| STR-020 (optional presence) | 9.5k | 42 | 172 |
| PRT-001 (freshness, excess) | 6.4k | 12 | 231 |
| PRT-002 (relation core and flow) | 19.3k | 23 | 224 |
| FND-004 (the oxc adapter, mostly vendored) | 28k | 2 | 2 |

**tsc, the ceremony experiment:**

- FND-046 to FND-061 ran under the full 4-reviewer workflow: 16 issues, 14 with 1 round and 0 findings, about 39 h in total (about 2.4 h each).
- FND-062 to FND-082 ran under config-light (one combined reviewer, fix and re-ask the same reviewer only on disputes, no attestation): 21 issues from 10-01 07:21 to 10-02 03:26 (about 57 min each).
- FND-084 to FND-097 went back to the full workflow: 1 to 2 rounds and 0 to 4 findings each.

**tsc2, per issue** (full rounds; "light" means light fix checks):

| Issue | Full rounds | Major findings by round (fidelity + rust) | Notes |
|---|---|---|---|
| FND-001 | 3 + light | r1: 2 (one shared by both reviewers); r2: 1 (shared); r3: 0 | Gate leaks, which led to D-015 |
| FND-002 | 1 + 3 light | 0 | |
| FND-003 | 3 + light | 1; 1; 0 | |
| FND-004 | 4 | r1 interrupted; r2: 1; r3: 1; r4: 0 | |
| SYN-001 | 2 + 3 light | 2; 0 | |
| SYN-002 | 5 | 4; 3; 1; 2; 0 | Rounds 4 and 5 needed operator approval (cap was 3) |
| SYN-003 | 3 + light | 1; 2; 0 | |
| SYN-005 | 7 + 2 after the re-port (9) | 1; 3; 1; 1; 1; 1; 2; re-port: 2 total | Blocked at caps 3 and 7; re-ported per D-074 |
| SYN-006 | 3 | 1; 1 (performance); 0 | User-ordered audit repairs |
| SYN-004 | 1 + light | 0 (16 minor) | |
| BND-001 | 3 | 1; 2 (one defect); 0 | Quadratic binder diagnostics allocated 4.3 GB (D-084) |
| BND-002 | 1 + light | 0 | |
| CHK-001 | 1 + light | 0 | |
| CHK-002 | 3 | 3; 1; 0 | |
| CHK-003 | 5 | r1: 2; …; r5: 0 | First invocation stopped as `Blocked` (D-091) |
| INT-001 | 4 | 4; 3; 2; 0 | 9 majors in total |
| INT-002 | 2 | 2; 0 | |
| CHK-004 | ≥ 10, still open | 5; 4; 1; 3; 2; 1; 3; 4; 2; 3 | Re-planned (D-103) |

By area, tsc2 averaged about 2.75 full rounds for FND, about 3.8 for SYN, 2 for BND, 3 for CHK-001 to CHK-003 and 3 for INT. CHK-004 alone exceeds the totals of whole areas. In CHK-004, the Rust-quality reviewer found nothing in rounds 6 to 8. Fidelity majors did not converge (1 to 4 per round), because each round sampled a different slice of a closure of about 1,100 branches.

### 2.8 What this says about issue size

- **Size was not the predictor.** A 1.5k-line issue (STR-006) took 18 rounds; tsc2's 11k-line scanner (SYN-001) and 16k-line parser (SYN-002) took 2 and 5.
- **Convergence came from a complete oracle and a closed dependency set.** SYN-001 and SYN-002 had a syntax oracle over about 12,400 corpus units. BND-002 and CHK-001 were leaves. Issues that cut through the checker's mutually recursive core (STR-020, PRT-001 to PRT-003, CHK-004) did not converge. Each round found the next unported branch, and the profile hooks were being placed while the algorithm was being written (research note §6).
- **Small, well-specified, dev-only issues got almost nothing from 3 to 4 reviewers.** One reviewer found the same defects at about 40% of the time.
- **Implication for the fork:** issues should be defined by one subsystem, one concern, and a gate that is the full existing test set. Such issues behave like tsc2's leaf issues (1 round). The expensive "fidelity" axis mostly goes away, because the code is already Go-faithful and the Go baselines are the oracle. What remains to review is that the refactor preserves behavior and that the Rust is safe, and both are mechanical.

---

## 3. Progress reality for tsc2

### 3.1 Timeline

Times are commit times. "Since previous" is wall time from the previous issue commit. SYN-005 and SYN-006 ran in parallel with neighbouring issues (D-077 authorized parallel work), so their durations overlap.

| Commit | Date and time | Issue | Since previous | Rust lines added | Markdown lines added | Full rounds |
|---|---|---|---|---|---|---|
| ded6513 | 10-24 10:37 | Scaffold (plan, AGENTS.md, porting rules, contract, skill, scripts) | — | 0 | 3,512 | — |
| bb8181d | 10-24 11:44 | FND-001 workspace, lints, CI, references | 1h07 | 777 | 371 | 3 |
| eea8d98 | 10-24 12:34 | FND-002 core, runtime-shaped | 0h50 | 2,862 | 175 | 1 |
| 2ba7368 | 10-24 15:26 | FND-003 diagnostics | 2h52 | 9,197 | 219 | 3 |
| 261b1cf | 10-24 19:08 | FND-004 conformance harness | 3h42 | 8,065 | 237 | 4 |
| 1a08cdc | 10-24 19:08 | Loop script: heartbeat and background wait | — | — | — | — |
| 19bf0de | 10-24 22:01 | SYN-001 scanner | 2h53 | 11,177 | 329 | 2 |
| 4529974 | 10-25 08:40 | SYN-002 AST and parser | 10h39 | 15,831 | 417 | 5 |
| 59f39e5, e11a279 | 10-25 09:10, 09:33 | Codex support in the loop | — | — | — | — |
| 056975c | 10-25 10:19 | SYN-003 profile syntax gate | 1h39 | 1,773 | 249 | 3 |
| 785369f | 10-25 13:40 | SYN-005 doc comments | 3h21 (overlapping) | 3,623 | 604 | 9 |
| ddda5e5 | 10-25 15:41 | SYN-006 audit repairs (D-077) | 2h01 | 6,146 (−693) | 411 | 3 |
| 7e77770 | 10-25 16:52 | SYN-004 parser conformance and fuzz | 1h11 | 2,968 | 295 | 1 |
| bce81b9 | 10-25 21:22 | BND-001 binder | 4h30 | 5,050 (−785) | 318 | 3 |
| 8aaf598 | 10-25 21:46 | BND-002 flow graph | 0h24 | 1,042 | 144 | 1 |
| 5948162 | 10-25 23:09 | CHK-001 types and interning | 1h23 | 3,055 | 207 | 1 |
| a666416 | 10-25 23:58 | CHK-002 checker skeleton | 0h49 | 2,277 | 293 | 3 |
| fb06aad | 10-26 23:05 | CHK-003 symbol types and type nodes | 23h07 | 27,692 | 1,636 | 5 |
| 95e6ef0 | 10-27 11:46 | INT-001 PackageDeclaration import | 12h41 | 6,594 | 466 | 4 |
| dd285ae | 10-27 15:42 | INT-002 typed-AST contract and first lowering | 3h56 | 3,504 | 298 | 2 |
| 5dd7095 | 10-28 08:18 | Rules: whole functions and branch inventory | — | 0 | 172 | — |
| (uncommitted) | since 10-27 15:42 | CHK-004 object members, plus relater and instantiation (D-103) | ≥ 16h | about 16.3k (4,649 lines inserted in 74 tracked files, about 11.6k lines in 49 untracked files) | 43.7 KB work item, 218 KB inventory | ≥ 10 |

Totals: 20 issues `Done` in about 4 days, and about 124k lines of Rust under `crates/`. The front end (scanner, parser, binder, flow) took about 1.5 days. The checker core (CHK-003 and CHK-004) has taken 2.5 days without finishing.

### 3.2 Where it slowed, and why

1. **SYN-002 and SYN-005 (10-25).** The round cap turned review into operator gates: SYN-002 needed operator-authorized rounds 4 and 5, and SYN-005 was `Blocked` at 3 (D-065) and at 7 (D-071). JSDoc parsing is an intricate state machine, and each round found one more resumption or ownership bug (D-067 to D-070). A user audit then found that SYN-005 and SYN-001 to SYN-003 had replaced source algorithms. That led to the SYN-005 re-port (D-074), the SYN-006 repairs (D-077) and the rules in D-072, D-073 and D-076.
2. **CHK-003 (23 h).** The first invocation implemented only literal widening and stopped as `Blocked` with no external blocker (D-091). That produced the completion rule and the removal of the cap (`fb06aad`). The resumed work grew to 27.7k Rust lines and 5 rounds. Shared input ownership, canonical symbols, nested query frames and global initialization (D-093 to D-098) were all design work that a port of a garbage-collected program needs and a Rust port does not provide for free.
3. **INT-001 (12.7 h, 4 rounds, 9 majors).** This was the boundary to the runtime crate (D-099, D-100): the depth of the default stack, generic substitution, and member chains.
4. **CHK-004: the re-plan in D-103.** The row covered member resolution. Member resolution calls the relater (union signatures, index applicability, discriminants, mapped relations) and instantiation (mappers, reference members), and the plan had assigned those to CHK-005 and CHK-006. Under "no stand-ins" and "dependencies found mid-issue are ported whole", each review round found 1 to 4 more missing or replaced branches. At round 10 a full walk of the inventory found about 76 gaps, a third of them in relater and instantiation code. Splitting into prerequisite issues would have split an interleaved uncommitted tree, so D-103 absorbed the whole relation algorithm (`relater.go`, 5,047 lines of Go) and the instantiation core into CHK-004. Root cause: the plan's rows were cut by feature topic, not by the Go call graph. `checker.go` (32,817 lines) and `relater.go` form one strongly connected component, so any feature-shaped row inside it has an open closure.

### 3.3 Size of a typical work item and of the inventory

- **Work items** (18 files, excluding the inventory): median about 15 KB and about 180 lines. Range: 6.2 KB (BND-002) to 98.7 KB and 1,407 lines (CHK-003, which retold every round). CHK-004 is 43.7 KB and 621 lines, with 471 of those in its Review section.
- **CHK-004 inventory** (`tsc2:docs/work-items/CHK-004-inventory.md`): 2,382 lines and 218 KB. It has 181 function sections in 5 groups: A properties, B indexes and keys, C mapped and display, D constraints and instantiation, E relater. Rows: 847 `ported`, about 120 `deferred`, 22 `deleted`, 6 `gated`, and about 100 marked `GAP`. It was built by "five independent read-only walks against the pin" while the tree was being edited concurrently.
- **Format** (`tsc2:docs/work-items/README.md`, 74 lines): Status and review base, then sections for port map, sizing, branch inventory (one table per function: Go lines, branch, Rust location, status), plan, decisions and divergences, failing evidence, verification, review (per round: counts, one line per major) and blocker.
- **Decisions log:** `decisions.md` reached 134 KB with 103 entries in 4 days. D-001 to D-073 are table rows of about 1 to 4 lines. From D-074 on, entries became free-form sections of 10 to 175 lines.

### 3.4 Both attempts stalled at the same place

| | tsc PRT-003 | tsc2 CHK-004 |
|---|---|---|
| Scope | Combined apparent members, union and intersection property synthesis, discriminated targets | Object members, apparent types, union and intersection properties, indexes, mapped types, then the relater and instantiation core |
| State | `Review`, round 12, uncommitted (40 files changed, +3,806/−1,416) | `In progress`, round 10, uncommitted (about 16k lines) |

This is the strongest argument for starting from a complete port (ts-rust) rather than porting slices.

---

## 4. Diagnostics design

| | tsc (`tsc:docs/architecture.md` §"Diagnostics and recovery", FND-003) | tsc2 (FND-003; D-003, D-023 to D-027; `crates/core/src/structured/`, `diagnostics.rs`, `messages/`) |
|---|---|---|
| Codes | Its own stable `STCxxxx` codes for everything, from a closed descriptor registry binding each code to one category and severity. All were errors. | The pin's codes and text for every ported check (D-003). A catalog of 2,229 messages is generated from `diagnostics_generated.go` and has a freshness gate (D-023). `STC` codes are only for what the pin lacks: 24 so far, including STC0001 (internal failure), STC0002 (limit), STC0003 (split surrogate), STC0004 to STC0021 (profile syntax rules), STC0022 (suppression directive), STC0023 (incomplete port) and STC0024 (intrinsic call). Codes are never reused and every one is an error. |
| Structure | Template id plus typed arguments, including signed 64-bit numbers as JSON numbers; primary span and label; related spans as notes; closed help payloads (`DefinitionLift`, `SignatureLift`, `CandidateList`, `TypeMismatch`, `ResolutionFailure`, `AbiMismatch`, `InvalidIndex`, `MissingCases`, `LostNarrowing`, `Fix`); machine edits only when unambiguous and span-safe. Completeness rules per category (for example, a missing member requires the receiver definition, spelling candidates and repair text). | `StructuredDiagnostic` is the pin's `ast.Diagnostic` facts: an `Option<Span>` (`None` means file-less), category, message and arguments formatted once at construction, the chain stored flat in pre-order with depths (no recursion to compare, render or drop), related information nested at most 4 deep, and a typed `Help` enum (`ReportInternalError`, `Limit(LimitReason)`, `SyntaxProfile(SyntaxRule)`). |
| Order | Deterministic: source, span, code, stable tie-breaker | The pin's `CompareDiagnostics` key for key, and its dedupe (D-026) |
| Rendering | `error[STCxxxx]: …`, then `--> path:line:col`, the source window with one line above and below, display-column carets, `help:` blocks and `note:` blocks. The renderer never re-runs analysis. | The runtime's renderer, ported with `RenderLimits`, a truncation marker and its 10 goldens byte for byte (D-027): `severity: message`, `--> path:line:col` with 1-based byte columns, one line above and below, carets in terminal columns (tabs to stops of 4, `unicode-width`), then help, then notes with their own source blocks. JSON output. The pin's `file(line,col)` UTF-16 form stays in the harness. |
| Runtime projection | n/a | `to_runtime()` produces `Diagnostic { severity, span, message, help, notes }`; every category except `Suggestion` is an error (D-025) |
| Budgets | `DiagnosticBudget`: count, fact nodes, display depth and retained bytes, plus a prebuilt emergency root | `RenderLimits`. Diagnostic and search work is charged to `MAX_TYPE_WORK` and `MAX_PARSER_DIAGNOSTIC_WORK` (D-077, D-090). |
| LLM-facing rules | "Every error diagnostic is independently useful to an LLM." The correctness reviewer asks, per changed diagnostic, whether an LLM could fix it in one shot from the output alone. Lifted facts come from the failing relation step (PRT-006 retired re-verifying repairs, user decision 2026-10-15). | The fidelity reviewer's item 5 asks whether the JSON or text output alone gives the facts and the fix. Every divergence in `typescript-differences.md` carries "Repair guidance". `SyntaxRule::repair()` gives a fix sentence per profile rule (for example, for JSX: "Use a .ts file and ordinary function calls to construct values."). Limits carry the runtime's help lines. D-088 rejects `@ts-ignore`, `@ts-expect-error` and `@ts-nocheck`. |
| Open problems | Large and costly. Its own wording diverged from TypeScript, and the completeness rules generated review findings. | I-004: rendering cost is O(diagnostics × line length); fuzz inputs are capped at 32 KiB until HRD-002. |

**For the fork:** ts-rust already reproduces the pin's codes, text and order, because it passes the Go baselines. Add only tsc2's layer on top:

- the typed `Help` facts and STC catalog;
- the runtime projection and renderer;
- profile-rule repair text;
- suppression-directive rejection.

Defer tsc's richer lifted-fact payloads (definition and signature lifts) to later, as `Help` variants attached at specific failing sites (missing member, call mismatch). Do not re-implement them as a parallel diagnostic system.

---

## 5. Feature flags and profile hooks

**`Features`** (`tsc2:crates/semantic/src/profile/mod.rs`, SYN-003):

- **Shape:** `bit_flags! pub struct Features: u8 { ASYNC, GENERATORS, USING, OVERLOADS, SYMBOLS, TEMPLATE_INDEX_SIGNATURES, ALL }`, empty by default. A flag removes only a syntax restriction; it supplies no checking or runtime support.
- **Gate:** `check_syntax(parsed, features)` binds the file and walks the immutable pin AST with `hook_profile_syntax` at each node. It runs `overloads::overload_signatures` over the source binder's symbol tables unless `OVERLOADS` is set. Output is sorted by (pos, end, rule) and deduplicated.
- **Diagnostics:** `ProfileDiagnostic { rule: SyntaxRule, range }` becomes a structured diagnostic with `Help::SyntaxProfile(rule)`. Permanently excluded forms always reject: JSX (TSX is rejected whole at the input boundary, D-054), decorators, namespaces, `var`, `delete`, `import =` and `export =`, `require`, `with`, and runtime evaluation (D-055: name-based, even when shadowed). Deferred forms reject unless their flag is set.
- **Fuzz property:** with every feature on, the gate only removes diagnostics (D-080).
- **Classification:** a profile rejection classifies a corpus case as `excluded:<rule>` or `deferred` (D-057). SYN-003 moved 4,270 classification rows, all derived from an emitted rule.
- **Deferred to later issues:** rules that need binding or types (merged overloads across files, export aliases, resolved index domains, expando writes) were left to PRF-005 and PRF-007, because SYN-003 had no checker.

**Profile hooks** (`tsc2:docs/porting-rules.md` §"Profile hooks", AGENTS.md "Sources of truth"):

- Each rule lives at one named site in the ported algorithm, `hook_<rule>`, listed in `typescript-differences.md`. A hook only turns an acceptance into a rejection, or adds a diagnostic. It never changes a type the pin computes for an accepted program. "Profile acceptance implies pin acceptance."
- **Narrowing is a post-pass** (PRF-003): compare the pin's narrowed type at each read with the type the profile allows, and reject on any difference. The ported `flow` walk stays pin-exact.
- **Actually built:** only `hook_profile_syntax`, `hook_diagnostic_suppression` and `hook_split_surrogate_escape`. The relation hooks (PRF-002, 13 rules such as invariant mutable arrays and method parameter contravariance), the narrowing post-pass (PRF-003, 7 rules), assertions and casts (PRF-004) and index signatures (PRF-005) were planned but never started.
- **tsc in comparison:** implemented 47 divergence rules (115 KB `typescript-differences.md`) in its own algorithms. After MAINT-007 it moved to "hooks only reject", and PRT-002 found that its earlier flow both rejected programs the pin accepts and accepted 5 programs the pin rejects.
- **For the fork:** this design fits a strip-and-refactor approach better than it fitted porting. ts-rust's relater and flow are complete, so the hook table (PRF-000: rule to site) can be written by reading ts-rust code. Each hook is a small, testable change against a stable baseline: the pin's result for an accepted program must not change, which the Go baselines in `pin-lib` mode show.

---

## 6. tsc2 decisions: which still apply

Legend: **A** still applies as written; **Ad** applies after adaptation; **X** no longer applies (port-specific, superseded, or already handled in ts-rust).

| ID | One-line summary | For the fork |
|---|---|---|
| D-001 | The typed-AST target is the runtime's `typed_ast.rs` via a path dependency; extensions go upstream | A |
| D-002 | Prelude source (superseded the same day by D-006) | X |
| D-003 | Keep the pin's codes, spans and text; byte-match `.errors.txt` through a ported `typeToString` | A (ts-rust already does this) |
| D-004 | Edition 2024, stable 1.98.1 pinned | Ad (ts-rust uses nightly for edit builds and 1.95.0 for release; pin one stable for gates) |
| D-005 | Implement `submilli-rules.md` as it stands | A |
| D-006 | Global scope only from the runtime's `PackageDeclaration`s; no ECMA lib in the product | A |
| D-007 | Runtime `TypedAst` and `Type` are the contract; extensions land upstream first | A |
| D-008 | `pin-lib` `.d.ts` mode is for the harness only | A |
| D-009 | "Static calling" means `Dispatch::Static` interfaces plus call-kind resolution at check time | A |
| D-010 | Test files see internal exports | A |
| D-011 | Crate and package names | X |
| D-012 | Production clippy config in its own directory with a self-test | A |
| D-013 | `check.sh` fails without the workspace | X (trivial) |
| D-014 | CI verified locally; first hosted run deferred | X |
| D-015 | Curated production gate plus review-only catch-all; deny becomes forbid; any warning fails | A (through the ratchet, §7.2) |
| D-016 | The typed-ast crate owns lowering, the validator and the Submilli rules | A |
| D-017 | Index-precondition std methods banned even after a check | Ad (allow one audited helper module) |
| D-018 | Core mirrors the runtime's core API field for field | A (public boundary) |
| D-019 | One `LineIndex` for pin UTF-16 positions and runtime byte columns | A |
| D-020 | `Budget` uses the runtime's limit names and values | A |
| D-021 | Sealed arena ids; a foreign or unallocated lookup is an `InternalError` | Ad (target for replacing ts-rust's leaked arenas) |
| D-022 | `Utf16String` for JS string values, with no `Ord` | Ad (check ts-rust's string representation) |
| D-023 | Message catalog generated from `diagnostics_generated.go`, with a freshness gate | Ad (ts-rust has `tools/ts_diagnostics_codegen`) |
| D-024 | `StructuredDiagnostic` with a flat chain and typed help | A |
| D-025 | Runtime projection: every category except `Suggestion` is an error | A |
| D-026 | The pin's `CompareDiagnostics` order and dedupe | A (already in ts-rust) |
| D-027 | Text renderer is the runtime's, with `RenderLimits` and its goldens; JSON | A |
| D-028 | `option-mismatch` when a case turns off part of the strict family | A |
| D-029 | Exclude inputs by unit kind (tsconfig, js, jsx, json) | A |
| D-030 | Read the runtime suite through git objects at a pinned commit | A |
| D-031 | Compare through a port of the pin's error-baseline writer | Ad (ts-rust's own baseline code) |
| D-032 | Worker processes with 10 s and 2 GiB bounds, round-robin | A |
| D-033 | Classification precedence; committed `classification.tsv` | A |
| D-034 | Facade re-exports the runtime-shaped core types | A |
| D-035 | Scanner scope and token goldens | X |
| D-036 | Scanner bounds: regex nesting, bigint bits, regex recovery bytes | Ad (re-site in ts-rust's scanner) |
| D-037 | Own `bit_flags!` macro instead of the `bitflags` crate | X |
| D-038 | Line separator in a regex: TS1161 from the checker's rescan | X |
| D-039 | Split surrogate escape becomes STC0003, a strict divergence | A (profile hook) |
| D-040 | JSDoc type forms parsed as the pin parses them | X |
| D-041 | Identifier text stored as a source range | X |
| D-042 | `MAX_PARSER_NESTING` = 384 | Ad (re-measure on ts-rust's parser) |
| D-043 | Syntax oracle over both corpora | Ad |
| D-044 | A regex recovery charge implies a syntax error | Ad (only if D-036's bound is kept) |
| D-045 | `collectExternalModuleReferences` deferred | X |
| D-046 | Order of a parsed file's diagnostics | X |
| D-047 | Template rescan sites | X |
| D-048 | `MAX_PARSER_REREAD_FACTOR` = 64 | Ad |
| D-049 | Longest-match keyword suggestion (superseded by D-077) | X |
| D-050 | Role enums per keyword field | X |
| D-051 | Scanner `set_text` removed | X |
| D-052 | `@ts-check` and `@ts-nocheck` pragmas ported | X (ts-rust has them; D-088 governs rejection) |
| D-053 | std keyed hash for maps keyed by source data (superseded by D-077) | X (its Fx-for-ids split is still useful) |
| D-054 | Profile gate is an additive pass over the immutable AST; TSX rejected at input | A |
| D-055 | Reject calls named `require`, `eval` or `Function` by name, even when shadowed | A |
| D-056 | Overload and index-domain syntax boundary | A (binder-based per D-077) |
| D-057 | How profile diagnostics classify corpus runs | A |
| D-058 | Pin baseline-writer limitations (I-002) | A |
| D-059, D-060 | Overload scope fixes (superseded by D-077) | X |
| D-061 | Mirror the runtime's `DocComment` values; doc grammar in syntax | A |
| D-062 | Bounded, checked doc-comment offsets | A |
| D-063, D-064 | JSDoc boundary parser and owner stack (superseded by D-074) | X |
| D-065, D-066, D-071 | Round caps of 3 and 7 and the stops they caused | X (the lesson: no caps) |
| D-067 to D-070 | SYN-005 resumption repairs | X |
| D-072 | Use the Rust ports as starting points | X (the fork is stronger) |
| D-073 | Four permitted adaptation categories | A (as the refactor boundary) |
| D-074 | SYN-005 re-port with source functions | X |
| D-075 | `MAX_DOC_COMMENT_WORK` bounds the runtime's span search | A (if the runtime doc grammar is ported) |
| D-076 | Clean-code guidance aligned to the porting boundary; no unsafe | A |
| D-077 | Restore source design; `KeyedState` hashing; std `RandomState` banned | A (the hashing part); X (the rest) |
| D-078 | What "corpus syntax classification complete" means | A |
| D-079 | Adversarial corpus and its expectations | A |
| D-080 | Stable in-tree fuzzer with process isolation | A |
| D-081 | Binder publishes an immutable `BoundFile` with a `NodeLinks` side table | X (the pattern helps the ownership refactor) |
| D-082 | `.symbols` declaration slice matching | X |
| D-083 | Expando assignments are not bound | Ad (make it a profile hook that rejects, not a deletion) |
| D-084 | `MAX_BINDING_DIAGNOSTIC_BYTES` (the pin's quadratic conflict reports) | A |
| D-085 | Flow publication boundary | X |
| D-086 | Type construction before dependent checker phases | X |
| D-087 | Bound type construction; keep TS2590; `Fatal::Limit` | A |
| D-088 | Reject suppression directives (STC0022) | A |
| D-089 | STC0023 incomplete-port diagnostic | Ad (reuse the idea for stripped features) |
| D-090 | Charge checker orchestration and diagnostic searches to `MAX_TYPE_WORK` | A |
| D-091, D-092 | Preserve and resume CHK-003 | X |
| D-093 | Owned facts for named-type ordering | Ad (when removing global registries) |
| D-094 | `ProgramInputs` owns the parsed and bound pairs; canonical symbols | Ad |
| D-095 | Count nested declaration query frames against the resolution depth | A |
| D-096 | Complete `initializeChecker` global initialization | X |
| D-097 | Remove superseded borrowed checker entry points | X |
| D-098 | Bind canonical queries to one immutable input set (owner token) | Ad |
| D-099 | Runtime package boundary (`submilli-engine` path dependency at a pinned commit, `PackageScope`) | A |
| D-100 | Product intrinsic contracts (JSON, assert, STC0024) | A |
| D-101 | Publish the runtime AST from immutable `CheckedFacts`; lowering never queries the checker | A |
| D-102, D-103 | CHK-004 dependency scope and the re-plan | X (the lesson: plan along the call graph) |

---

## 7. Recommendations for the ts-rust fork

### 7.1 Copy (as-is or nearly)

| Source | Destination role |
|---|---|
| `tsc2:AGENTS.md` sections "Decision policy" and "Completion and stopping rule", nearly verbatim | The new AGENTS.md. This is the single most effective process change. |
| `tsc2:docs/decisions.md` header and table format (ID, date, issue, question, decision, rule, reverse-by) | Decision log. Limit each entry to 3 lines; put longer reasoning in `docs/decisions/D-NNN.md` only when needed. |
| `tsc2:docs/issues.md` format (also tsc's): repro, observed, pin behavior, owner, "remove in the fixing change" | Known defects |
| `tsc2:lints/production/clippy.toml` and `lints/production/fixtures/*` | Target production gate (§7.2) |
| `tsc2:crates/core/src/hashing.rs` and its tests | Keyed maps for source-keyed data |
| `tsc2:crates/core/src/budget.rs`, `failure.rs`, `compile_error.rs` | One budget, `Fatal`, and the runtime `CompilerFailure` projection |
| `tsc2:crates/core/src/messages/stc.rs` and `SyntaxRule` | STC codes and repair text; continue the numbering |
| `tsc2:crates/semantic/src/profile/` (`Features`, the gate, overload grouping) | Profile syntax gate, ported onto ts-rust's AST and binder |
| `tsc2:crates/core/src/structured/` and `diagnostics.rs`, `rendering.rs` | Typed help, runtime renderer, JSON |
| `tsc2:crates/conformance/src/{fuzz,adversarial.rs,runtime_suite.rs}`, `fuzz-seeds/`, `adversarial-expectations.tsv`, `scripts/derive-runtime-pin-expectations.sh` | Hardening and the runtime-suite oracle |
| `tsc2:.agents/skills/implement-plan-issue/reviewers/fix-check.md`, `tsc2:.claude/commands/implement-plan-issue.md` | Unchanged |
| `tsc2:scripts/implement-plan-issue-loop.sh` | Base of the new loop (§7.6) |
| `tsc:scripts/check-test-skips.py` | `#[ignore]` ban |
| Product spec documents: `tsc2:docs/language-profile.md`, `typescript-differences.md`, `submilli-rules.md`, `runtime-contract.md`, `typed-ast-extensions.md` | Product spec. Re-baseline the issue references (PRF-000, I-001). |

### 7.2 Adapt

1. **The no-panic gate becomes a ratchet.** ts_goport cannot pass tsc2's gate on day 1 (§1.11).
   - Run the production clippy pass with the deny set and the disallowed lists at `-W`, with `--message-format=json`.
   - Count hits per (file, lint) and compare with a committed `lints/ratchet.tsv`.
   - Fail on any increase, on any file that is new or newly touched and has a nonzero count, and on a stale baseline (counts that dropped but were not lowered in the file).
   - A module that reaches zero graduates: add an inner `#![deny(...)]` for the set. Extend `workspace_policy.rs` so that it rejects removing a graduated `deny`, and rejects any `allow` of these lints outside tests.
   - The end state is tsc2's forbid gate with an empty ratchet file. Strip before measuring: the counts in §1.11 include LSP, emitter and API code that will be deleted.
2. **Sync and thread types.** Decide early (D-style) whether the product checker runs single-threaded, which was tsc2's choice. If parallel checking stays, limit `Mutex`, atomics and `Builder::spawn` to one audited module, banned elsewhere by path. Either way, ban process-global statics, `thread_local!` and leaks outright. They are the memory model that tsc2's AGENTS.md forbade carrying over from ts-rust.
3. **`catch_unwind` and `gopanic.rs`.** Go's panic and recover emulation is the largest semantic refactor. Convert each `recover` site to `Result` propagation, or to an explicit cancellation value, before banning `catch_unwind`. Handle it as its own phase with its own issues.
4. **Stack.** Replace `stack_size` and `stacker` with `Budget` depth bounds at shared recursion entries, measured at one supported stack size (tsc2 used `RUST_MIN_STACK` 1.5 MiB in the fuzzer). Keep the explicit work stacks ts-rust already has.
5. **AGENTS.md "Rust, not Go in Rust"** becomes "Refactor boundary". Keep D-073's four categories (fallibility, memory and execution safety, idiomatic representation, profile soundness hooks) and add one: deletion of out-of-scope features (LSP, emit, tsconfig, JS). Any other change to an algorithm is a major finding. This is the fork version of the D-077 lesson.
6. **Work-item template** (`tsc2:docs/work-items/README.md`): replace the port map and branch inventory with a change map. It lists the modules touched, the concern (lint family, global removal, feature strip, or hook), the expected ratchet delta, and the expected change to the test set: names removed, each with a reason for stripped features. Keep failing evidence, verification, the review section (counts and one line per major) and the blocker section. Limit the file to about 20 KB and record current state only.
7. **`check.sh`.** Keep tsc2's `gate()` structure and fixture self-tests. The test gate becomes ts-rust's own protected set: goport tests compared per name with `scripts/goport/compare-tests.py`, plus the conformance classification. Run `--conformance` and the fuzzer as in tsc2.
8. **Dependency closure.** Bring back tsc's `check-runtime-dependencies.py` for the compiler crate only. ts-rust has 97 lock entries, and the runtime path dependency adds more. tsc2 had no check at all.
9. **Reviewer templates.**
   - `rust.md`: refactor boundary, panics, globals, ownership, ratchet honesty.
   - New `behavior.md` replaces `fidelity.md`: given the protected-set diff and the change map, check that every lost test name is an intended strip, that no type or diagnostic changed for a retained case, and that hooks only reject.
   - `performance.md`: use ts-rust's timing tools; doubling ratios are still the evidence.

### 7.3 Drop

- **tsc governance:** hash-bound attestations, `cargo policy` (8.2k lines), review-candidate bundles, MAINT reconciliation issues (MAINT-006 alone: 7 rounds and 46 findings on governance), the performance-domain registry in `policy/project.toml`, and the 4-perspective review on every issue.
- **tsc safety machinery:** manual inventories (`docs/no-panic/*.md`), vendored oxc and stacker forks and their verify and quality scripts, `check-no-panic-closure.py`, `check-audit-no-panic.py`, `fetch-no-panic-dependencies.py`, `run-no-panic-ci.sh`, `docs/experiments/*`, and the hand-written tsconfig and JSONC harness (about 85 of tsc's 97 FND issues).
- **tsc2 port machinery:** "Size before starting" at about 2,000 Go lines, whole-function branch inventories, the per-branch fidelity reviewer, STC0023 deferral boundaries, and reading tsrs and ts-rust as references. In the fork the code is the reference.
- **Round caps of any kind.** Use instead: no cap, plus "after a recurring finding, re-audit the cause" (tsc2), plus a forced re-plan decision after 3 full rounds on one issue. That last rule is in ts-rust's own AGENTS.md ("After 3 rounds of one lane, root decides again (take, drop or redesign)"). It is a decision, not a stop.

### 7.4 Plan shape for the fork

Phases follow the evidence in §2.8: every issue keeps a complete oracle and a closed dependency set.

1. **Baseline (1 to 2 issues).** Pin the Go commit and the fork commit, and update `fetch-references.sh`. Record the protected set: test names, gate items and corpus classification at the fork point. Add `check.sh`, the CI lane, the decision log, issues.md and the loop.
2. **Strip (about 5 to 10 issues, one per subsystem).** Remove LSP and language service, API and IPC, emitter and transformers, declaration emit (keep it if INT-003 export needs it), project and tsconfig, watch, and the npm, wasm and pprof tooling. Each strip issue removes only tests mapped to the stripped feature. Re-measure the §1.11 counts after this phase and size the next phase from them.
3. **Safety refactor (many small issues, ratchet-driven).** In this order: (a) globals and leaks, to owned `Program` and `Checker` state using the D-021, D-094 and D-098 patterns; (b) `gopanic`, `catch_unwind` and recover, to `Result`; (c) explicit panics, unwrap and expect, to `InternalError`; (d) stack, to `Budget` bounds; (e) indexing, arithmetic and casts, by module; (f) keyed maps for source keys. Each issue covers one module group and one lint family: a mechanical change of about 3k lines or less, with no behavior change, gated by the protected set.
4. **Product boundary (from tsc2).** Runtime core types and projection, `PackageDeclaration` import (INT-001 design, D-099 and D-100), typed-AST lowering from immutable facts (D-101), STC catalog, `Features` and the syntax gate (SYN-003), suppression rejection (D-088).
5. **Profile hooks (PRF).** First write the hook table by reading ts-rust's relater and flow (PRF-000). Then relation hooks, the narrowing post-pass, casts and index rules. Each hook must leave pin-accepted programs' types unchanged in `pin-lib` mode.
6. **Hardening.** Fuzzer and adversarial corpus extended to the binder and checker, scaling tests, determinism.

### 7.5 Skill for the fork

Take tsc2's 7-step skill and change:

- **Step 1:** select, then size by modules touched and ratchet delta, not by Go closure.
- **Step 2:** the change map replaces the port map and inventory.
- **Step 3:** record the protected-set baseline for the touched area, and for hooks, failing profile tests.
- **Step 4:** refactor within the boundary.
- **Step 5:** run gates, the ratchet and the protected-set compare.
- **Step 6:** review. Use 1 reviewer (`rust.md` plus the behavior checklist) for mechanical strip and safety issues; tsc's config-light data shows about 2.5 times the throughput, and tsc's full-ceremony small issues found almost nothing. Use 2 reviewers (`behavior.md` and `rust.md`) for product-boundary and profile-hook issues. Add `performance.md` when an issue is tagged `perf`. Keep the major and minor rules and the light fix check.
- **Step 7:** commit, without pushing.

Keep the completion rule and the decision policy unchanged.

### 7.6 Loop script for the fork

Start from `tsc2:scripts/implement-plan-issue-loop.sh`. Keep its jq progress filters, heartbeat, STALL warning, background wait ceiling and Codex writable roots. Change:

1. **Resume.** When an `In progress` or `Review` row exists, start a session that resumes it in place (the skill already supports resuming), instead of exiting with code 3. Today a long issue stops the loop until a human intervenes.
2. **Post-session verification.** Run `check.sh` (including the protected-set compare and the ratchet), not only fmt, clippy and tests.
3. **Per-iteration record.** Write a summary line with issue, wall time, turns, rounds and token use to `.git/…-logs/summary.tsv`, so that cost per issue is measured instead of reconstructed from git log, as this report had to do.
4. **Tests.** Port the mock-agent tests from `tsc:scripts/tests/test_roadmap_loop.py`.

### 7.7 Risks to decide early (record as decisions)

- **Threads.** Product single-threaded or not; this decides the sync and spawn bans (§7.2 item 2).
- **Toolchain.** ts-rust uses nightly for edit builds. The tsc2 gate assumed one pinned stable (D-004). Clippy output differs across toolchains, so pin the gate's toolchain.
- **`arithmetic_side_effects`.** tsc2 named it "the first lint to demote" if it costs more than it catches. With about 870k lines, measure its count after the strip before committing to it.
- **Runtime dependency.** `submilli-engine` brings a 365-crate closure. Decide whether the compiler calls it at check time, in which case it needs a closure audit, or only shares its types, in which case consider asking for a types-only crate (D-001 already asked for an upstream `submilli-typed-ast` split).
