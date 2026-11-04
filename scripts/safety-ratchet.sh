#!/usr/bin/env bash
# The panic ratchet (D-016, lints/README.md "Ratchet"): check, update,
# selftest or report. The work is in scripts/safety_ratchet.py.
exec python3 "$(dirname "${BASH_SOURCE[0]}")/safety_ratchet.py" "$@"
