#!/usr/bin/env bash
# The conformance floor (D-003, D-030): runs the compiler runner over the whole
# corpus in pin mode and compares the results with the fork point's
# (conformance/baseline.tsv.gz) and the recorded exclusions
# (conformance/exclusions.tsv) through scripts/conformance-compare.py; then
# the corpus in submilli mode (PRF-000, D-852): each case of `.ts` files
# through the product against the same program in pin mode, classified, with the
# inclusion invariant checked (the `submilli_mode` test, conformance/submilli).
set -uo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/conformance.sh [check|run|compare|submilli]

  check    run, then compare, then submilli (default; the conformance stage
           of scripts/check.sh): both modes, each reported
  run      run the compiler runner over the whole corpus into $CONFORMANCE_OUT
  compare  compare the results of the last run with the floor
  submilli the corpus in submilli mode: the `submilli_mode` test, its
           classification and the inclusion invariant (conformance/submilli;
           log in $CONFORMANCE_OUT/submilli.log)

Environment:
  TS_PIN_DIR        tsc/ directory of the pinned TypeScript checkout
                    (default ~/git/refs/typescript/tsc; scripts/fetch-references.sh)
  CONFORMANCE_JOBS  child processes at once (default: online cores)
  CONFORMANCE_OUT   output directory (default target/conformance): results.tsv,
                    run.log, regressions.tsv (every regression and the exclusion
                    line covering it) and the children's tmp/
USAGE
}

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2

export TS_PIN_DIR=${TS_PIN_DIR:-$HOME/git/refs/typescript/tsc}
# Absolute: cargo runs the test binary from the crate directory.
out=${CONFORMANCE_OUT:-$PWD/target/conformance}
[[ $out == /* ]] || out=$PWD/$out
results=$out/results.tsv

run() {
  local jobs=${CONFORMANCE_JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}
  rm -rf "$out/tmp" "$results" "$out/regressions.tsv" && mkdir -p "$out/tmp" || return 1
  echo "corpus: $jobs jobs, results in $results"
  local started=$SECONDS
  # The whole corpus: a filter or shard from the caller's environment would
  # read as lost passes.
  env -u COMPILER_RUNNER_FILTER -u COMPILER_RUNNER_SHARD \
    COMPILER_RUNNER_JOBS="$jobs" COMPILER_RUNNER_TMP="$out/tmp" COMPILER_RUNNER_RESULTS="$results" \
    cargo test --release --locked -p submilli-tsc-conformance --test baselines -- compiler_runner::test_local \
    >"$out/run.log" 2>&1
  local status=$?
  echo "corpus: $((SECONDS - started)) s"
  # The runner fails on any failure outside its known_failures.txt; the floor
  # decides instead, so a failing runner that wrote its results is compared.
  if [[ ! -s $results ]]; then
    echo "corpus: no results (runner exit $status); see $out/run.log"
    tail -n 20 "$out/run.log"
    return 1
  fi
  ((status == 0)) || echo "corpus: the runner reported failures (exit $status); comparing with the floor"
}

compare() {
  [[ -s $results ]] || { echo "no results at $results; run first"; return 1; }
  python3 scripts/conformance-compare.py --report "$out/regressions.tsv" "$results"
}

# The corpus in submilli mode (PRF-000): the whole corpus, so a filter from the
# caller's environment would read as lost cases.
submilli() {
  mkdir -p "$out" || return 1
  echo "submilli mode: the cases of .ts files through the product against the same program in pin mode"
  local started=$SECONDS
  env -u SUBMILLI_MODE_FILTER -u UPDATE_SUBMILLI_MODE \
    cargo test --release --locked -p submilli-tsc-conformance --test submilli_mode -- --nocapture \
    >"$out/submilli.log" 2>&1
  local status=$?
  echo "submilli mode: $((SECONDS - started)) s"
  grep -oE 'submilli_mode: [0-9]+ case.*' "$out/submilli.log"
  if ((status != 0)); then
    echo "submilli mode: failed (exit $status); see $out/submilli.log"
    grep -E '^(---|[0-9]+ submilli-mode failure)' "$out/submilli.log" | head -n 20
    return 1
  fi
  echo "submilli mode: the inclusion invariant holds; counts as committed"
}

case ${1:-check} in
  check)
    run && compare
    pin=$?
    submilli
    sub=$?
    echo "conformance: pin mode $( ((pin == 0)) && echo ok || echo FAILED ), submilli mode $( ((sub == 0)) && echo ok || echo FAILED )"
    ((pin == 0 && sub == 0))
    ;;
  run) run ;;
  compare) compare ;;
  submilli) submilli ;;
  -h | --help) usage ;;
  *) echo "unknown argument: $1 (use --help)" >&2; exit 2 ;;
esac
