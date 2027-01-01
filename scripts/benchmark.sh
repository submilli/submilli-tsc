#!/usr/bin/env bash
# The time of this compiler's front end beside the runtime's current one
# (HRD-005, D-1801): every number of conformance/performance/front-ends.tsv again,
# in one command.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/benchmark.sh [check|update]

  check    time both front ends, print the table, and fail where a ratio is
           past its committed ceiling (default)
  update   write the numbers to conformance/performance/front-ends.tsv; a
           ceiling stays as it is, and a new group gets one

Both front ends are timed in one process, in turn, on the same programs: the
pin's cases of one file, the programs of upstream's suites and its curated
packages. It is no stage of scripts/check.sh: the machine is shared (D-2092).

Environment:
  TS_PIN_DIR         tsc/ directory of the pinned TypeScript checkout
                     (default ~/git/refs/typescript/tsc)
  BENCHMARK_ROUNDS   how often each front end is asked about each program (5)
  BENCHMARK_JOBS     threads at once (4)
  BENCHMARK_FILTER   only the programs whose `<group>: <name>` holds the text
  BENCHMARK_TRACE    set: each program as it starts (+) and ends (-), to find
                     one that ends the process
USAGE
}

cd "$(dirname "${BASH_SOURCE[0]}")/.."
mode=${1:-check}
case $mode in
  check | update) ;;
  -h | --help) usage; exit 0 ;;
  *) usage >&2; exit 2 ;;
esac

root=$PWD
cases=${TS_PIN_DIR:-$HOME/git/refs/typescript/tsc}/testdata/tests/cases
[[ -d $cases ]] || { echo "no $cases: run scripts/fetch-references.sh" >&2; exit 1; }
cd crates/submilli-tsc-contract-parity
scratch=$root/target/benchmark
mkdir -p "$scratch"
# The suites' programs, of this pin: the test that runs them writes them.
env -u UPSTREAM_FILTER -u UPSTREAM_UPDATE -u UPSTREAM_REPORT -u SUBMILLI_UPDATE_FIXTURES \
  UPSTREAM_PROGRAMS="$scratch/programs.json" \
  cargo test --release --locked --test upstream -- --exact upstream >"$scratch/programs.log" 2>&1 ||
  { tail -n 30 "$scratch/programs.log" >&2; exit 1; }
cargo run --release --locked -q -p submilli-tsc-benchmark -- \
  "$mode" "$scratch/programs.json" "$cases" "$scratch" \
  "$root/conformance/performance/front-ends.tsv"
