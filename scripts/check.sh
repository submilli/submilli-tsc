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
  selftest     self-tests of the floor comparison (scripts/conformance-compare-test.py)
               and of the gate's reporting of both modes and the `typed` and
               `interventions` stages' calls (scripts/conformance-selftest.sh),
               and of the `test` stage's rerun of timing tests
               (scripts/retry-timing-tests.py selftest)
  refs         the pinned TypeScript checkout exists at the pin
  interventions  every change to a crate ported from the pin is marked
               `SUBMILLI INTERVENTION (<id>)` and listed in docs/interventions.md
               (scripts/check-interventions.py selftest and check; D-231), and
               the hook table of docs/divergences.md places every row that
               changes what `submilli` mode reports (scripts/check-hook-table.py
               selftest and check; D-853)
  contract     the contract crate submilli-front-end and the engine are the
               crates.io releases scripts/fetch-references.sh names, one of
               each, made from CONTRACT_PIN's sources, and no feature of
               submilli-front-end in cargo's resolution
               (scripts/check-contract.py selftest and check); the parity
               table docs/diagnostics-parity.tsv is the runtime's diagnostics
               at that pin (scripts/diagnostics-parity.py selftest and check)
  fmt          cargo fmt --check
  codegen      the generated AST files match tools/ts_ast_codegen
  clippy       cargo clippy --workspace --all-targets -D warnings, and the
               harness targets that --all-targets skips (baselines, soak, typed_ast,
               submilli_mode)
  test         cargo test --release --workspace, and the syntax gate's tests
               with every language feature off (--no-default-features) and
               every Cargo feature on (--all-features); a run whose only failures
               are wall-clock tests reruns each alone, single-threaded, and
               passes if each passes alone (scripts/retry-timing-tests.py, D-870)
  baselines    the suites of the `baselines` test other than the corpus (support,
               units_*, project_checks)
  typed        the TypeScript conformance on the `TypedAst` (INT-028, D-233): the
               pin's cases of `.ts` files through TscFrontEnd against the pin's
               `.types`, ratcheted by conformance/typed-ast/ (the `typed_ast` test);
               the unit tests of the `submilli_mode` runner
  soak         1,000 corpus configurations in one process: resident memory
               flat after the warm-up, live heap back to the byte
               (crates/submilli-tsc-conformance/tests/soak.rs)
  ratchet      the panic ratchet: scripts/safety-ratchet.sh selftest and check
               (lints/ratchet.tsv, lints/README.md)
  crashes      the crash corpus through the release CLI: scripts/crash-corpus.py
               selftest and check (lints/known-crashes.tsv)
  fuzz         the fuzzer: generated programs through the front end in worker
               processes for 30 s, after its supervisor's self-test (the `fuzz`
               binary of crates/submilli-tsc-conformance; HRD-001). A longer run:
               docs/architecture.md, "Fuzzing"
  parity       the parity harness, its own workspace that builds the engine
               at the pin: fmt, clippy, and its tests (the engine compiling
               through this compiler's FrontEnd, the run tests, the facade
               beside the engine, the detectors of the run-time causes and
               the differential fuzz, which need node on the PATH; D-238)
  upstream     upstream's own test suites at the contract pin through this
               compiler, by upstream's own runners: its fixtures, diagnostic
               snapshots, test262 and TypeScript suites; every case gives
               upstream's outcome or has its line in
               conformance/upstream/ledger.tsv (the parity crate's `upstream`
               test; INT-156, D-1005)
  conformance  only with --conformance: the corpus floor in pin mode
               (scripts/conformance.sh; conformance/baseline.tsv.gz, exclusions.tsv),
               and the corpus in submilli mode, classified, with the inclusion
               invariant checked (the `submilli_mode` test; conformance/submilli;
               PRF-000, D-852)

Options:
  --conformance    also run the conformance stage
  --only STAGES    comma-separated subset of the stages above
  -h, --help       show this help

Environment:
  TS_PIN_DIR        tsc/ directory of the pinned TypeScript checkout
                    (default ~/git/refs/typescript/tsc; scripts/fetch-references.sh)
  CONFORMANCE_JOBS  child processes for the corpus (default: online cores)
USAGE
}

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2

PIN=3e9236361fa97a9e6c685f4833ac457ae2d8c50a
export TS_PIN_DIR=${TS_PIN_DIR:-$HOME/git/refs/typescript/tsc}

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

stage_selftest() {
  python3 scripts/conformance-compare-test.py && scripts/conformance-selftest.sh &&
    python3 scripts/retry-timing-tests.py selftest && python3 scripts/lanes-selftest.py
}

stage_refs() {
  local head
  head=$(git -C "$TS_PIN_DIR" rev-parse HEAD 2>/dev/null) || {
    echo "no Git checkout at $TS_PIN_DIR; run scripts/fetch-references.sh"
    return 1
  }
  [[ $head == "$PIN" ]] || { echo "$TS_PIN_DIR is at $head, expected $PIN"; return 1; }
  [[ -d $TS_PIN_DIR/testdata/tests/cases && -d $TS_PIN_DIR/testdata/baselines/reference ]] || {
    echo "$TS_PIN_DIR has no testdata"
    return 1
  }
}

# The hook table of docs/divergences.md places every row that changes what
# `submilli` mode reports (PRF-000, D-853).
stage_interventions() {
  python3 scripts/check-interventions.py selftest && python3 scripts/check-interventions.py check &&
    python3 scripts/check-hook-table.py selftest && python3 scripts/check-hook-table.py check
}

# The contract is upstream's released crate at the pin (D-994, INT-150).
# The parity table's generated columns are the runtime's diagnostics at
# the contract pin (DIA-002, principle 8 of docs/diagnostics.md).
stage_contract() {
  python3 scripts/check-contract.py selftest && python3 scripts/check-contract.py check &&
    python3 scripts/diagnostics-parity.py selftest && python3 scripts/diagnostics-parity.py check
}

stage_fmt() { cargo fmt --all --check; }

stage_codegen() {
  cargo run --locked --quiet -p ts_ast_codegen -- check crates/submilli-tsc-core/src/astdata/syntax_kind.rs &&
    cargo run --locked --quiet -p ts_ast_codegen -- check-ast crates/submilli-tsc-core/src/astdata/ast_generated.rs
}

# `baselines`, `soak` and `typed_ast` are `test = false`, which --all-targets
# skips (I-002).
stage_clippy() {
  cargo clippy --locked --workspace --all-targets -- -D warnings &&
    cargo clippy --locked -p submilli-tsc-conformance --test baselines --test soak --test typed_ast \
      --test submilli_mode -- -D warnings
}

# The syntax gate is built three ways (PRF-001, D-857, PRF-014): the
# product's default features (the workspace run), every language feature
# off (--no-default-features) and every Cargo feature on. A run whose only
# failures are tests that measure wall-clock time reruns each alone, and
# passes if each passes alone (scripts/retry-timing-tests.py, D-870).
timed_cargo_test() { python3 scripts/retry-timing-tests.py run -- cargo test "$@"; }
stage_test() {
  timed_cargo_test --release --locked --workspace --no-fail-fast &&
  timed_cargo_test --release --locked -p submilli-tsc --no-default-features --no-fail-fast \
      --lib --test gate &&
  timed_cargo_test --release --locked -p submilli-tsc --all-features --no-fail-fast \
      --lib --test gate
}

# `baselines` is `test = false`, so --workspace skips it; the corpus
# (compiler_runner::test_local) is the conformance stage.
stage_baselines() {
  cargo test --release --locked -p submilli-tsc-conformance --test baselines --no-fail-fast -- \
    --skip compiler_runner::test_local
}

# The TypeScript conformance on the `TypedAst` (INT-028): `typed_ast` is
# `test = false`, so --workspace skips it. The unit tests of the `submilli`
# mode runner (`submilli_mode`, also `test = false`) run here too, without its
# corpus run, which `conformance` makes (PRF-000).
stage_typed() {
  cargo test --release --locked -p submilli-tsc-conformance --test typed_ast &&
  cargo test --release --locked -p submilli-tsc-conformance --test submilli_mode -- \
    --skip submilli_mode --exact
}

# The panic ratchet (D-016): its self-test on lints/ratchet-fixture and the
# production gate's fixtures, then the counts of the production crates.
stage_ratchet() { scripts/safety-ratchet.sh selftest && scripts/safety-ratchet.sh check; }

# The crash corpus (D-016): every adversarial shape through the release CLI
# in a child process with CPU and memory limits, against
# lints/known-crashes.tsv.
stage_crashes() {
  python3 scripts/crash-corpus.py selftest &&
    cargo build --release --locked -p submilli-tsc --bin submilli-tsc &&
    python3 scripts/crash-corpus.py check
}

# The fuzzer (HRD-001): programs made of the seeds of `fuzz-seeds/` and the
# gate's own seed, each through TscFrontEnd in a worker process. A defect
# fails the stage and leaves its replay file in target/fuzz.
stage_fuzz() {
  cargo build --release --locked -p submilli-tsc-conformance --bin fuzz &&
    "${CARGO_TARGET_DIR:-target}/release/fuzz" selftest &&
    "${CARGO_TARGET_DIR:-target}/release/fuzz" run --seconds 30
}

# The parity harness (D-094, D-224) is its own workspace: no crate of this
# one depends on the engine. Release, as upstream's entry points need the
# stack of an optimized build. The benchmark (HRD-005) is built for its lints
# alone: `scripts/benchmark.sh` runs it.
stage_parity() {
  (
    cd crates/submilli-tsc-contract-parity &&
      cargo fmt --check &&
      cargo clippy --release --locked --all-targets -- -D warnings &&
      cargo test --release --locked --no-fail-fast &&
      cargo fmt -p submilli-tsc-benchmark --check &&
      cargo clippy --release --locked -p submilli-tsc-benchmark -- -D warnings
  )
}

# Upstream's suites (INT-156): `upstream` is `test = false`, so the `parity`
# stage skips it. The stage runs every case and writes nothing, whatever the
# caller's environment asks of the test. The engine writes a line of its audit
# log for each host call of a case, some 1,700, which are left out.
stage_upstream() {
  (
    unset UPSTREAM_FILTER UPSTREAM_UPDATE UPSTREAM_REPORT SUBMILLI_UPDATE_FIXTURES
    cd crates/submilli-tsc-contract-parity &&
      cargo clippy --release --locked --test upstream -- -D warnings &&
      cargo test --release --locked --test upstream 2>&1 | grep -v '^\[security\] '
  )
}

# The soak test has its own stage and target: it measures its whole process.
stage_soak() { cargo test --release --locked -p submilli-tsc-conformance --test soak; }

# The corpus floor in pin mode (D-003, D-030): scripts/conformance.sh runs the
# whole corpus and compares it with conformance/baseline.tsv.gz and
# conformance/exclusions.tsv; then the corpus in submilli mode (PRF-000).
stage_conformance() { scripts/conformance.sh check; }

gate plan stage_plan
gate selftest stage_selftest
gate refs stage_refs
gate interventions stage_interventions
gate contract stage_contract
gate fmt stage_fmt
gate codegen stage_codegen
gate clippy stage_clippy
gate test stage_test
gate baselines stage_baselines
gate typed stage_typed
gate soak stage_soak
gate ratchet stage_ratchet
gate crashes stage_crashes
gate fuzz stage_fuzz
gate parity stage_parity
gate upstream stage_upstream
gate conformance stage_conformance

if ((${#failures[@]})); then
  echo "check.sh: FAILED: ${failures[*]}"
  exit 1
fi
echo 'check.sh: all stages passed'
