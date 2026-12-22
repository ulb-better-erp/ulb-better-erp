#!/usr/bin/env bash
# The shard matrix of a nightly mutation run (mutation.yml, job test-map;
# okf/ops/ci.md, #758): lists the mutants the shards mutate and sizes the
# shards with the plan given as $1 (`cargo xtask mutation-shards`). The scope
# below is the scope of the shard call (test the_shard_count_lists_the_scope_the_shards_mutate).
set -euo pipefail
plan=${1:?selected or full}
cargo mutants --list --workspace --exclude 'src/zones/*.rs' > mutants.txt
# The same mutants with package and line, for `cargo xtask test-map`.
cargo mutants --list --json --workspace --exclude 'src/zones/*.rs' > mutants.json
cargo xtask mutation-shards "$plan" mutants.txt
