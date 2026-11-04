# Upstream

## Pin

The checker reproduces the Go code of
[`microsoft/TypeScript`](https://github.com/microsoft/TypeScript) under `tsc/` (TypeScript
7.1.0-beta):

- Commit: [`3e9236361fa97a9e6c685f4833ac457ae2d8c50a`](https://github.com/microsoft/TypeScript/commit/3e9236361fa97a9e6c685f4833ac457ae2d8c50a)
  (2026-10-19), the `gitHead` of the npm build `typescript@7.1.0-beta`.
- Reference checkout: `~/git/refs/typescript`, made and kept at the pin by
  `scripts/fetch-references.sh`. It is read-only data: `tsc/internal` is the Go source that settles
  semantic questions, and `tsc/testdata` holds the corpus and the expected baselines that the
  ported compiler runner compares against (`TS_PIN_DIR`, default `~/git/refs/typescript/tsc`).
  Nothing in this repository builds or runs it.

## Fork point

This repository forks [`pingdotgg/ts-rust`](https://github.com/pingdotgg/ts-rust) at `main`
[`620020295c64ff80debd9c58f37c68857f155aad`](https://github.com/pingdotgg/ts-rust/commit/620020295c64ff80debd9c58f37c68857f155aad)
(2026-10-27), already ported to the pin above. At the fork point the compiler runner passed all
13,728 configurations of the corpus in every baseline kind (`docs/plan.md`, "Starting point").
The `origin` remote is that project; this fork never pushes to it.

The upstream project's history, pin tooling (`UPSTREAM.json`, `scripts/upstream`), earlier pins
(`fed0bf24149f`, `673a5f17d713`, and `microsoft/typescript-go` before 2026-09-29) and process
documents are in Git history at the fork point; FND-001 deleted them from the tree.

## Moving to a later pin

There is no pin tooling yet. A move is its own plan issue: update the pin in
`scripts/fetch-references.sh`, `scripts/check.sh` and this file, port the Go changes between the
two commits function by function (the `// Go: file.go:LINE` markers locate them; CLN-001 later
replaces them with line-free references), run the checks below, and keep the floor of
`scripts/check.sh --conformance`.

## Pin bump checks

Some port-only shortcuts are exact only while some Go code stays as it is. At each pin bump, check
each one against Go at the new pin (`git diff <old>..<new> -- tsc/internal` in the reference
checkout lists the Go changes), and fix or drop the shortcut when the condition no longer holds.
DEL-005 deleted the hand-proved memos that had entries here (identmatch1, the distribution memo,
`member_mask` with the `is_weak_type` bits, `UnionCalls`); their Go code runs again.

- The `flags.rs` of `crates/submilli-tsc-{core,syntax,binder,checker}` hold Go's integer flag and
  enum consts, kept in step by hand (ARC-007 split the one file by the crate that reads each type).
  Compare it with `internal/{ast,binder,checker,core}` at the new pin.
