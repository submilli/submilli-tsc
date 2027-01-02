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

Ensures $SUBMILLI_PUBLIC_DIR (default ~/git/submilli-public) holds the
runtime contract's pin 9552962d (D-994, D-2187): it clones submilli/submilli-runtime
there when the directory does not exist, and otherwise fetches only the
pinned commit's objects (no branch, ref or working tree changes), for
reading upstream's source at the pin. cargo builds nothing from it: the
contract crate and the engine are the crates.io releases made from it,
submilli-front-end 0.9.1 (CONTRACT_FRONT_END) in the product crates and
submilli-engine 0.6.10 (CONTRACT_ENGINE) in the parity harness. A re-pin
moves the three together; scripts/check.sh's `contract` stage holds the
manifests, the locks and the releases to them.

~/git/submilli (spec.md) is not fetched here.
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

CONTRACT_PIN=9552962d32ee7e5690dbfc5b3416053768236d40
CONTRACT_FRONT_END=0.9.1
CONTRACT_ENGINE=0.6.10
CONTRACT_URL=https://github.com/submilli/submilli-runtime.git
public=${SUBMILLI_PUBLIC_DIR:-$HOME/git/submilli-public}
if [[ ! -d $public/.git ]]; then
  git clone --filter=blob:none "$CONTRACT_URL" "$public"
fi
git -C "$public" cat-file -e "$CONTRACT_PIN^{commit}" 2>/dev/null ||
  git -C "$public" fetch --no-tags "$CONTRACT_URL" "$CONTRACT_PIN"
echo "submilli-public: $public holds $(git -C "$public" rev-parse --short "$CONTRACT_PIN^{commit}")"
