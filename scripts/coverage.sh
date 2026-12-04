#!/usr/bin/env bash
# Line coverage of the test suite (cargo llvm-cov) with floors for the whole workspace, the
# admin crate and the shop preset. The floors are set a little under the measured baseline
# (docs: ADR/SLO); raise them when coverage grows, never lower them to make a change pass.
#
#   scripts/coverage.sh            # needs: cargo install cargo-llvm-cov; rustup component add llvm-tools-preview
set -euo pipefail

MIN_TOTAL="${MIN_TOTAL:-70}"
MIN_ADMIN="${MIN_ADMIN:-55}"
MIN_SHOP="${MIN_SHOP:-80}"
OUT="${OUT:-target/llvm-cov-summary.json}"

cargo llvm-cov --locked --workspace --exclude ui8kit_minijinja --ignore-filename-regex "crates/ui8kit/" --json --summary-only --output-path "$OUT"

python3 - "$OUT" "$MIN_TOTAL" "$MIN_ADMIN" "$MIN_SHOP" <<'PY'
import json, sys
path, floors = sys.argv[1], {"total": float(sys.argv[2]), "crates/admin/": float(sys.argv[3]), "src/presets/shop": float(sys.argv[4])}
data = json.load(open(path))["data"][0]
groups = {key: [0, 0] for key in floors}
for f in data["files"]:
    lines = f["summary"]["lines"]
    groups["total"][0] += lines["covered"]; groups["total"][1] += lines["count"]
    for prefix in ("crates/admin/", "src/presets/shop"):
        if "/" + prefix in f["filename"].replace("\\", "/"):
            groups[prefix][0] += lines["covered"]; groups[prefix][1] += lines["count"]
failed = False
for key, (covered, count) in groups.items():
    if count == 0:  # e.g. a single-preset export without the shop
        print(f"skip {key:<18} no lines"); continue
    percent = 100.0 * covered / count if count else 0.0
    ok = percent >= floors[key]
    failed |= not ok
    print(f"{'ok  ' if ok else 'FAIL'} {key:<18} {percent:5.1f}% lines ({covered}/{count}), floor {floors[key]:.0f}%")
sys.exit(1 if failed else 0)
PY
