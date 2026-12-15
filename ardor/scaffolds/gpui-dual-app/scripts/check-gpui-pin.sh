#!/usr/bin/env bash
# check-gpui-pin.sh — the GPUI pin-exactness gate.
#
# GPUI is consumed from crates.io. The pin is exact iff EVERY
# gpui / gpui_platform dependency entry in the surface crate's
# manifest carries an exact `=0.3.0` requirement and NO entry
# carries a floating form (a caret/bare version, or any git
# branch/tag/rev-less reference). A violation is reported BY NAME
# (PIN-FLOATING / PIN-UNPINNED) and the script exits 1. Run from
# the workspace root:
#   bash scripts/check-gpui-pin.sh
set -u
cd "$(dirname "$0")/.."
manifest="crates/gpui-dual-app-surface-gpui/Cargo.toml"
want="0.3.0"
fail=0
entries="$(grep -cE '^(gpui|gpui_platform) ' "$manifest")"
if [ "$entries" -lt 3 ]; then
    echo "PIN-UNPINNED: expected at least 3 gpui/gpui_platform entries in $manifest, found $entries"
    fail=1
fi
while IFS= read -r line; do
    if printf '%s' "$line" | grep -qE 'git =|branch|tag =|rev ='; then
        echo "PIN-FLOATING: non-crates.io or floating reference in entry: $line"
        fail=1
        continue
    fi
    if ! printf '%s' "$line" | grep -qE "\"=$want\"|version = \"=$want\""; then
        echo "PIN-UNPINNED: entry does not carry the exact =$want pin: $line"
        fail=1
    fi
done <<EOF
$(grep -E '^(gpui|gpui_platform) ' "$manifest")
EOF
if [ "$fail" -eq 0 ]; then
    echo "GPUI-PIN: PASS ($entries entries, every one an exact =$want crates.io pin)"
fi
exit "$fail"
