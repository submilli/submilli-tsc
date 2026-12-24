#!/usr/bin/env bash
# The selftest of the gate's reporting of both modes (PRF-000, D-852):
# scripts/conformance.sh's `submilli` step and `check`, and scripts/check.sh's
# `typed`, `upstream` and `interventions` stages, each run with stubs of `cargo` and
# `python3` first on the PATH, so that a failing step is shown to fail the
# stage, the caller's environment is shown not to pick cases, and the
# `interventions` stage is shown to run the hook table's selftest and check.
# Run by the `selftest` stage.
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2

tmp=$(mktemp -d) || exit 2
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin" "$tmp/out"

# The stub cargo: the corpus run of the pin (`--test baselines`) writes a
# result and exits $STUB_PIN; the `submilli_mode` test prints its summary on
# the line libtest starts (as under RUST_TEST_THREADS=1), logs whether a case
# filter reached it, and exits $STUB_SUBMILLI; the `typed_ast` test exits
# $STUB_TYPED; the `upstream` test logs what reached it of the variables that
# change its run and exits $STUB_UPSTREAM; anything else exits 0.
cat >"$tmp/bin/cargo" <<'STUB'
#!/usr/bin/env bash
case " $* " in
  *" --test baselines "*)
    echo "pass" >"$COMPILER_RUNNER_RESULTS"
    exit "${STUB_PIN:-0}" ;;
  *" --test submilli_mode "*)
    echo "filter: ${SUBMILLI_MODE_FILTER-unset}"
    echo "update: ${UPDATE_SUBMILLI_MODE-unset}"
    echo "arguments: $*"
    # libtest shows the summary of a passing test only with --nocapture.
    [[ " $* " == *" --nocapture "* || " $* " == *" --skip "* ]] &&
      echo "test submilli_mode ... submilli_mode: 1 case(s): 1 pass"
    if [[ ${STUB_SUBMILLI:-0} != 0 ]]; then
      echo "1 submilli-mode failure(s):"
      echo "--- a.ts ---"
    fi
    exit "${STUB_SUBMILLI:-0}" ;;
  *" --test typed_ast "*) exit "${STUB_TYPED:-0}" ;;
  *" test "*" --test upstream "*)
    echo "upstream: ${UPSTREAM_FILTER-}${UPSTREAM_UPDATE-}${UPSTREAM_REPORT-}all"
    exit "${STUB_UPSTREAM:-0}" ;;
esac
exit 0
STUB
# The stub python3: the floor's comparison exits $STUB_COMPARE.
cat >"$tmp/bin/python3" <<'STUB'
#!/usr/bin/env bash
echo "python3 $*" >>"$STUB_PYTHON_LOG"
exit "${STUB_COMPARE:-0}"
STUB
chmod +x "$tmp/bin/cargo" "$tmp/bin/python3"

export STUB_PYTHON_LOG=$tmp/python.log
failures=0
# expect NAME WANTED-STATUS NEEDLE COMMAND...: the command exits non-zero iff
# WANTED-STATUS is `fail`, and its output holds NEEDLE.
expect() {
  local name=$1 wanted=$2 needle=$3
  shift 3
  local output status
  output=$(PATH="$tmp/bin:$PATH" CONFORMANCE_OUT="$tmp/out" "$@" 2>&1)
  status=$?
  if [[ $wanted == fail && $status == 0 ]] || [[ $wanted == pass && $status != 0 ]]; then
    echo "$name: exit $status, expected to $wanted"
    echo "$output" | sed 's/^/    /'
    failures=$((failures + 1))
  elif [[ $output != *"$needle"* ]]; then
    echo "$name: no '$needle' in:"
    echo "$output" | sed 's/^/    /'
    failures=$((failures + 1))
  fi
}

expect "submilli passes" pass "submilli_mode: 1 case(s): 1 pass" \
  env SUBMILLI_MODE_FILTER=x UPDATE_SUBMILLI_MODE=1 scripts/conformance.sh submilli
for variable in filter update; do
  if ! grep -q "$variable: unset" "$tmp/out/submilli.log"; then
    echo "submilli: the caller's $variable variable reached the test"
    failures=$((failures + 1))
  fi
done
if grep -q -- "--skip" "$tmp/out/submilli.log"; then
  echo "submilli: the corpus run was skipped"
  failures=$((failures + 1))
fi
# The step makes its output directory.
if ! PATH="$tmp/bin:$PATH" CONFORMANCE_OUT="$tmp/new/out" scripts/conformance.sh submilli >/dev/null 2>&1 ||
  [[ ! -f $tmp/new/out/submilli.log ]]; then
  echo "submilli: did not make its output directory"
  failures=$((failures + 1))
fi
expect "submilli fails" fail "submilli mode: failed (exit 1)" \
  env STUB_SUBMILLI=1 scripts/conformance.sh submilli
expect "submilli names the failing case" fail "--- a.ts ---" \
  env STUB_SUBMILLI=1 scripts/conformance.sh submilli
expect "check passes" pass "conformance: pin mode ok, submilli mode ok" \
  scripts/conformance.sh check
expect "check of a failing submilli mode" fail "pin mode ok, submilli mode FAILED" \
  env STUB_SUBMILLI=1 scripts/conformance.sh check
rm -f "$tmp/out/submilli.log"
expect "check of a failing floor" fail "pin mode FAILED, submilli mode ok" \
  env STUB_COMPARE=1 scripts/conformance.sh check
if [[ ! -f $tmp/out/submilli.log ]]; then
  echo "check: submilli mode did not run after the floor failed"
  failures=$((failures + 1))
fi
expect "typed of a failing typed_ast" fail "== typed: FAILED" \
  env STUB_TYPED=1 scripts/check.sh --only typed
expect "typed of a failing runner unit test" fail "== typed: FAILED" \
  env STUB_SUBMILLI=1 scripts/check.sh --only typed
expect "typed runs the runner's unit tests without its corpus run" pass \
  "arguments: test --release --locked -p submilli-tsc-conformance --test submilli_mode -- --skip submilli_mode --exact" \
  scripts/check.sh --only typed
expect "upstream of a failing case" fail "== upstream: FAILED" \
  env STUB_UPSTREAM=1 scripts/check.sh --only upstream
expect "upstream runs every case and writes nothing" pass "upstream: all" \
  env UPSTREAM_FILTER=x UPSTREAM_UPDATE=1 UPSTREAM_REPORT=y scripts/check.sh --only upstream
# The `interventions` stage runs the hook table's selftest and check.
: >"$STUB_PYTHON_LOG"
PATH="$tmp/bin:$PATH" scripts/check.sh --only interventions >/dev/null 2>&1
for call in "check-hook-table.py selftest" "check-hook-table.py check"; do
  if ! grep -q "$call" "$STUB_PYTHON_LOG"; then
    echo "interventions: no '$call'"
    failures=$((failures + 1))
  fi
done

if ((failures)); then
  echo "conformance selftest: $failures failure(s)"
  exit 1
fi
echo "conformance selftest: ok"
