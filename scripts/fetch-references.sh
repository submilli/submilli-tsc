#!/usr/bin/env bash
# Clone or update the read-only reference checkouts this repository compares
# against. They are data: read them, never build them from here or edit them.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/fetch-references.sh

Ensures $REFS_DIR/typescript (default ~/git/refs/typescript) is a checkout of
microsoft/TypeScript at the pin 3e9236361fa9 (TypeScript 7.1.0-beta), whose
tsc/ directory holds the Go source (tsc/internal) and the corpus and
baselines (tsc/testdata). scripts/check.sh reads it through TS_PIN_DIR.

The runtime checkouts (~/git/submilli-public, ~/git/submilli for spec.md) are
not fetched here; INT-001 pins the submilli-public commit the facade builds
against.
USAGE
}
[[ ${1:-} != -h && ${1:-} != --help ]] || { usage; exit 0; }

PIN=3e9236361fa97a9e6c685f4833ac457ae2d8c50a
refs=${REFS_DIR:-$HOME/git/refs}
dir=$refs/typescript

mkdir -p "$refs"
if [[ ! -d $dir/.git ]]; then
  git clone --filter=blob:none --no-checkout https://github.com/microsoft/TypeScript.git "$dir"
fi
if [[ $(git -C "$dir" rev-parse HEAD 2>/dev/null) != "$PIN" ]]; then
  git -C "$dir" cat-file -e "$PIN^{commit}" 2>/dev/null || git -C "$dir" fetch origin "$PIN"
  git -C "$dir" -c advice.detachedHead=false checkout --detach "$PIN"
fi
[[ -d $dir/tsc/testdata/tests/cases ]] || { echo "$dir/tsc/testdata is missing" >&2; exit 1; }
echo "typescript: $dir at $(git -C "$dir" rev-parse --short HEAD)"
