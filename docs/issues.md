# Known defects

Defects found outside the current issue's scope. Each entry: ID, minimal
repro, observed behavior, the pin's behavior, owning issue. The issue that
fixes an entry removes it in the same change. IDs are never reused.

## I-001 — Workspace tests race on the process-global node store

- Repro: `cargo test --release --locked --workspace` on macOS (2026-10-28,
  fork point `620020295`).
- Observed: 11 tests fail with `another thread published node stores while
  this thread built stores` (`crates/ts_goport/src/ast/store.rs:1352`) or
  panics in `ast/fields.rs:41` and `ast/node.rs:2397` that follow from it,
  in `format`, `ls`, `effect`, `api` and `tests/print_scope.rs`. All pass with
  `--test-threads=1`.
- Pin behavior: not applicable (the Go checker has no process-global node
  store).
- Owner: ARC-003 removes the global store. Until then `scripts/check.sh`
  runs tests with one test thread (`RUST_TEST_THREADS=1`); most of the
  failing tests are deleted with their subsystems in DEL-001 and DEL-002.
  (A twelfth failure, a formatter test reading `checker.ts` from the Go
  checkout, needs only `TS_GO_REPO`, which `scripts/check.sh` sets.)
