#!/usr/bin/env bash
# check-parity.sh — the dual-surface parity coverage gate.
#
# For every operation token in parity-ops.txt, verifies that:
#   (a) the token is exercised in EACH surface's tests/parity.rs, and
#   (b) each surface-level operation exists in EACH surface's
#       src/lib.rs.
# A missing operation is reported BY NAME (PARITY-MISSING) and the
# script exits 1. Run from the workspace root:
#   bash scripts/check-parity.sh
set -u
cd "$(dirname "$0")/.."
ops_file="scripts/parity-ops.txt"
gpui_lib="crates/gpui-dual-app-surface-gpui/src/lib.rs"
tui_lib="crates/gpui-dual-app-surface-tui/src/lib.rs"
gpui_parity="crates/gpui-dual-app-surface-gpui/tests/parity.rs"
tui_parity="crates/gpui-dual-app-surface-tui/tests/parity.rs"
fail=0
while IFS= read -r raw; do
    op="${raw%%#*}"
    op="$(printf '%s' "$op" | tr -d '[:space:]')"
    [ -z "$op" ] && continue
    for f in "$gpui_parity" "$tui_parity"; do
        if ! grep -q "$op" "$f"; then
            echo "PARITY-MISSING: operation '$op' not exercised in $f"
            fail=1
        fi
    done
    case "$op" in
        set_draft|add_draft|remove_by_id|status_text)
            for f in "$gpui_lib" "$tui_lib"; do
                if ! grep -q "pub fn $op" "$f"; then
                    echo "PARITY-MISSING: surface operation '$op' not defined in $f"
                    fail=1
                fi
            done
            ;;
    esac
done < "$ops_file"
if [ "$fail" -eq 0 ]; then
    echo "PARITY-COVERAGE: PASS (all operations in $ops_file exercised by both surfaces)"
fi
exit "$fail"
