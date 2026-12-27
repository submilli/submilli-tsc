---
name: release
description: Release the compiler's crates (submilli-tsc and its five library crates) to crates.io and GitHub Releases through a `vX.Y.Z` tag on `main`. Use when the operator asks for a release.
---

# Release

The crates `submilli-tsc-core`, `-syntax`, `-binder`, `-program`, `-checker`
and `submilli-tsc` share one version (`[workspace.package].version`) and are
released together. A release is an annotated `vX.Y.Z` tag on `main`, pushed to
the `github` remote (`submilli/submilli-tsc`). `.github/workflows/release.yml`
then:

1. verifies the tag and the crates;
2. publishes the crates to crates.io through Trusted Publishing, after the
   `crates-io` environment's reviewer approves;
3. creates the GitHub release from the tag's message.

An explicit request from the operator to release authorizes the version
commit, the tag and the push of `main` and the tag to `github`. Never push to
`origin` (pingdotgg/ts-rust). Treat the workflow as the authority if its
behavior changes.

## 1. Candidate and version

- The tree is clean, on `main` at `github/main`, no loop runs
  (`pgrep -f implement-plan-issue-loop.sh`), and the lanes are stopped
  (`scripts/lanes.py stop`, then `status`), as they push to `main`.
- The last commit passed the full gate (`scripts/check.sh --conformance`):
  every plan row commits only after it. A commit with no row (docs, plan)
  needs `scripts/check.sh` before release.
- Find the previous `v*` tag and read the range:
  `git log --oneline <prev>..HEAD`.
- Choose the version. While `0.x`:
  - a change to the public API of any of the crates (a public type, function,
    field, variant or feature) bumps the **minor** (`0.(Y+1).0`);
  - otherwise the **patch** (`0.Y.(Z+1)`).
  Name the version and the reason before editing.
- Check that neither the tag nor the version exists (`git tag -l`,
  `git ls-remote --tags github`, crates.io). An existing one is a resume case,
  never something to overwrite.

## 2. Version commit

- Set `[workspace.package].version` and the `version` of every internal path
  dependency (`submilli-tsc-* = { path = …, version = "=X.Y.Z" }`) to the new
  version.
- `cargo metadata --format-version 1 > /dev/null` to refresh `Cargo.lock`, and
  the same in `crates/submilli-tsc-contract-parity` (its own workspace, whose
  lock names the six crates too; the `parity` stage runs `--locked`);
  `git diff` of both locks changes only the six crates.
- `cargo publish --dry-run --locked --workspace --exclude submilli-tsc-conformance --exclude ts_ast_codegen --exclude ts_diagnostics_codegen`.
- Commit `Release vX.Y.Z` (with the usual co-author line).

## 3. Tag and push

- `git tag -a vX.Y.Z -m "<release notes: the plan rows and decisions since the last tag, by area>"`.
  If git answers that the tag exists, stop: it is not this release's.
  ts-rust's own tags are kept as `ts-rust/v*` and `origin` fetches no tags
  (`remote.origin.tagOpt --no-tags`), because ts-rust's `v0.1.0`..`v0.8.0`
  share our names; the first release pushed ts-rust's `v0.1.0` by mistake.
- Check `git rev-parse vX.Y.Z^{commit}` is `HEAD`.
- `git push github main`, then only that tag, by its full name:
  `git push github refs/tags/vX.Y.Z:refs/tags/vX.Y.Z` (never `--tags`).
- Tell the operator to approve the `crates-io` deployment in the workflow run.

## 4. Delivery

- Watch the run (`gh run watch -R submilli/submilli-tsc`). On a failure before
  publish, fix on `main`, and move the tag only if nothing was published; after
  a partial publish, rerun the workflow (it skips crates already published from
  the tag's commit, or from an earlier commit with the same package).
- Confirm every crate at the version on crates.io and the GitHub release.
- Report the version, the crates, the run and the release URL.
