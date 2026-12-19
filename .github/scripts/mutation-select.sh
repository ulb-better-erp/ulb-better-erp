#!/usr/bin/env bash
# Test selection per mutant (okf/ops/ci.md), the one setup shared by the
# nightly (mutation.yml, job mutation-shard) and the merge queue (ci.yml, job
# mutation): every mutant runs only the test programs that execute its
# function, as recorded in test-map.tsv of the same run (made by
# .github/scripts/mutation-coverage.sh and `cargo xtask test-map`).
# cargo-mutants calls cargo through `CARGO`; this points it to the stand-in
# `cargo xtask mutant-cargo`. Start cargo-mutants afterwards as
# `cargo-mutants mutants`, since `cargo mutants` sets `CARGO` back to cargo.
# Test in crates/xtask/tests/mutation_selection.rs.
set -euo pipefail
test -s test-map.tsv || { echo "::error::test-map.tsv is missing or empty"; exit 1; }
cargo build --quiet --package xtask
cp target/debug/xtask "$RUNNER_TEMP/xtask"
printf '#!/bin/sh\nexec "%s" mutant-cargo "$@"\n' "$RUNNER_TEMP/xtask" > "$RUNNER_TEMP/cargo-select"
chmod +x "$RUNNER_TEMP/cargo-select"
{
  echo "MUTANT_REAL_CARGO=$(command -v cargo)"
  echo "MUTANT_TEST_MAP=$PWD/test-map.tsv"
  echo "MUTANT_SOURCE_ROOT=${MUTANT_SOURCE_ROOT:?the checkout the stand-in compares with}"
  echo "CARGO=$RUNNER_TEMP/cargo-select"
} >> "$GITHUB_ENV"
