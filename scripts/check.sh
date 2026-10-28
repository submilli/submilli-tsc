#!/usr/bin/env bash
# Repository gate (AGENTS.md "Gates"). Every stage records its own status and
# the script fails at the end if any stage failed, so one failure does not
# hide the next.
set -uo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/check.sh [--conformance] [--only STAGES]

Stages, in order:
  plan         docs/plan.md table, owner references, decision ids (scripts/check-plan.py)
  refs         the pinned TypeScript checkout exists at the pin
  fmt          cargo fmt --check
  codegen      the generated AST files match tools/ts_ast_codegen
  clippy       cargo clippy --workspace --all-targets -D warnings
  test         cargo test --release --workspace
  baselines    the go_baselines suites other than the corpus (tsoptions,
               support, units_*, tsctests, project_lsp, astnav_api, transpile)
  ratchet      scripts/safety-ratchet.sh check (from SAF-001; skipped before)
  conformance  only with --conformance: the corpus floor in pin mode

Options:
  --conformance    also run the conformance stage
  --only STAGES    comma-separated subset of the stages above
  -h, --help       show this help

Environment:
  TS_GO_REPO        tsc/ directory of the pinned TypeScript checkout
                    (default ~/git/refs/typescript/tsc; scripts/fetch-references.sh)
  CONFORMANCE_JOBS  child processes for the corpus (default: online cores)
  RUST_TEST_THREADS test threads (default 1 until ARC-003; docs/issues.md I-001)
USAGE
}

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2

PIN=3e9236361fa97a9e6c685f4833ac457ae2d8c50a
export TS_GO_REPO=${TS_GO_REPO:-$HOME/git/refs/typescript/tsc}
# I-001: tests share the process-global node store until ARC-003 removes it.
export RUST_TEST_THREADS=${RUST_TEST_THREADS:-1}

conformance=false
only=''
while (($#)); do
  case $1 in
    --conformance) conformance=true; shift ;;
    --only) (($# >= 2)) || { echo '--only needs a value' >&2; exit 2; }; only=$2; shift 2 ;;
    -h | --help) usage; exit 0 ;;
    *) echo "unknown argument: $1 (use --help)" >&2; exit 2 ;;
  esac
done

wanted() {
  if [[ -n $only ]]; then
    [[ ",$only," == *",$1,"* ]]
  else
    [[ $1 != conformance || $conformance == true ]]
  fi
}

failures=()
gate() {
  local name=$1
  shift
  wanted "$name" || return 0
  echo "== $name"
  local started=$SECONDS
  if "$@"; then
    echo "== $name: ok ($((SECONDS - started)) s)"
  else
    echo "== $name: FAILED ($((SECONDS - started)) s)"
    failures+=("$name")
  fi
}

stage_plan() { python3 scripts/check-plan.py; }

stage_refs() {
  local head
  head=$(git -C "$TS_GO_REPO" rev-parse HEAD 2>/dev/null) || {
    echo "no Git checkout at $TS_GO_REPO; run scripts/fetch-references.sh"
    return 1
  }
  [[ $head == "$PIN" ]] || { echo "$TS_GO_REPO is at $head, expected $PIN"; return 1; }
  [[ -d $TS_GO_REPO/testdata/tests/cases && -d $TS_GO_REPO/testdata/baselines/reference ]] || {
    echo "$TS_GO_REPO has no testdata"
    return 1
  }
}

stage_fmt() { cargo fmt --all --check; }

stage_codegen() {
  cargo run --locked --quiet -p ts_ast_codegen -- check crates/ts_goport/src/astdata/syntax_kind.rs &&
    cargo run --locked --quiet -p ts_ast_codegen -- check-ast crates/ts_goport/src/astdata/ast_generated.rs
}

stage_clippy() { cargo clippy --locked --workspace --all-targets -- -D warnings; }

stage_test() { cargo test --release --locked --workspace --no-fail-fast; }

# go_baselines is `test = false`, so --workspace skips it; the corpus
# (compiler_runner::test_local) is the conformance stage. Three astnav tests
# compare with TypeScript's JavaScript build, read from node_modules/typescript
# beside the pinned checkout, which this repository does not install there
# (the checkout is read-only, D-028); DEL-001 deletes astnav with them.
stage_baselines() {
  cargo test --release --locked -p ts_goport --test go_baselines --no-fail-fast -- \
    --skip compiler_runner::test_local \
    --skip astnav_api::astnav_tokens::test_find_preceding_token \
    --skip astnav_api::astnav_tokens::test_get_token_at_position \
    --skip astnav_api::astnav_tokens::test_get_touching_property_name
}

stage_ratchet() {
  if [[ -x scripts/safety-ratchet.sh ]]; then
    scripts/safety-ratchet.sh check
  else
    echo 'skipped: scripts/safety-ratchet.sh does not exist yet (SAF-001)'
  fi
}

# Until FND-002 commits the floor (conformance/baseline.tsv.gz) and its compare
# script, every configuration must pass every baseline kind: that was the
# state at the fork point (13,728 of 13,728).
stage_conformance() {
  if [[ -x scripts/conformance.sh ]]; then
    scripts/conformance.sh check
    return
  fi
  # Absolute: cargo runs the test binary from the crate directory.
  local out=$PWD/target/conformance
  local jobs=${CONFORMANCE_JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}
  rm -rf "$out/tmp" && mkdir -p "$out/tmp" || return 1
  : >"$out/results.tsv"
  COMPILER_RUNNER_JOBS=$jobs COMPILER_RUNNER_TMP=$out/tmp COMPILER_RUNNER_RESULTS=$out/results.tsv \
    cargo test --release --locked -p ts_goport --test go_baselines -- compiler_runner::test_local \
    >"$out/run.log" 2>&1
  local status=$?
  awk -F '\t' '$1 != "baseline" {count[$1 "\t" $2]++} END {for (k in count) print count[k] "\t" k}' \
    "$out/results.tsv" | LC_ALL=C sort -k2
  local bad
  bad=$(awk -F '\t' '$1 != "baseline" && $1 != "pass" && $1 != "skip"' "$out/results.tsv" | head -n 20)
  if [[ -n $bad ]]; then
    echo 'results other than pass or skip (first 20):'
    echo "$bad"
    return 1
  fi
  grep -q . "$out/results.tsv" || { echo "no results; see $out/run.log"; return 1; }
  ((status == 0)) || { echo "compiler runner failed; see $out/run.log"; tail -n 20 "$out/run.log"; return 1; }
}

gate plan stage_plan
gate refs stage_refs
gate fmt stage_fmt
gate codegen stage_codegen
gate clippy stage_clippy
gate test stage_test
gate baselines stage_baselines
gate ratchet stage_ratchet
gate conformance stage_conformance

if ((${#failures[@]})); then
  echo "check.sh: FAILED: ${failures[*]}"
  exit 1
fi
echo 'check.sh: all stages passed'
