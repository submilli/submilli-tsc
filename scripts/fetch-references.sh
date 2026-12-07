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
runtime contract's pin 19268bf9 (D-224, D-240, D-288, D-308, D-341, D-413, D-433, D-451, D-689, D-702, D-750): it clones submilli/submilli-runtime
there when the directory does not exist, and otherwise fetches only the
pinned commit's objects (no branch, ref or working tree changes), for
reading upstream's source at the pin. CONTRACT_PIN is the `rev` of every
git dependency on submilli-runtime (`submilli-front-end` in the product
crates, the engine in the parity harness), which cargo builds from its own
copy; scripts/check.sh's `contract` stage holds them to it.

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

CONTRACT_PIN=19268bf96cd6f791624fb1f45351f857338472d6
CONTRACT_URL=https://github.com/submilli/submilli-runtime.git
public=${SUBMILLI_PUBLIC_DIR:-$HOME/git/submilli-public}
if [[ ! -d $public/.git ]]; then
  git clone --filter=blob:none "$CONTRACT_URL" "$public"
fi
git -C "$public" cat-file -e "$CONTRACT_PIN^{commit}" 2>/dev/null ||
  git -C "$public" fetch --no-tags "$CONTRACT_URL" "$CONTRACT_PIN"
echo "submilli-public: $public holds $(git -C "$public" rev-parse --short "$CONTRACT_PIN^{commit}")"
