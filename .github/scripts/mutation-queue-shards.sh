#!/usr/bin/env bash
# The mutants on the changed lines of a merge queue entry and its shards
# (ci.yml, job mutation-map; okf/ops/ci.md, #667, #748). Needs BASE.
#
# A shard gets at most PER_SHARD mutants: on 2026-12-20 an entry with 136
# mutants ran 17 per shard in 21 to 34 minutes (about 2 minutes a mutant
# with the first build), and one shard was cut off at its 35-minute timeout.
# At most MAX_SHARDS run, the max-parallel of the job mutation (half of the
# organisation's 20 runners, crates/xtask/tests/mutation_workflow.rs). The
# shards are numbered over all PER_SHARD-sized slices (TOTAL); a larger entry
# runs the first MAX_SHARDS of them and defers the rest to the nightly full
# run, listed as warnings, instead of running into the queue's timeout.
# crates/xtask/tests/queue_shards.rs checks the numbers against the timeouts.
set -euo pipefail
PER_SHARD=10
MAX_SHARDS=10
git diff "$BASE" HEAD -- '*.rs' ':!src/zones/' > queue.diff
touch mutants.txt
if [ -s queue.diff ]; then
  cargo mutants --list --in-diff queue.diff --workspace > mutants.txt || cargo xtask mutants-exit $?
  # The same mutants with package and line, for `cargo xtask test-map`.
  cargo mutants --list --json --in-diff queue.diff --workspace > mutants.json || cargo xtask mutants-exit $?
fi
mutants=$(wc -l < mutants.txt)
total=$(( (mutants + PER_SHARD - 1) / PER_SHARD ))
shards=$total
[ "$shards" -le "$MAX_SHARDS" ] || shards=$MAX_SHARDS
echo "$mutants mutants in $total shards of at most $PER_SHARD, $shards of them run"
if [ "$shards" -lt "$total" ]; then
  # Round-robin: the mutant on line i (from 0) belongs to shard i mod total.
  deferred=$(awk -v total="$total" -v run="$shards" '(NR - 1) % total >= run' mutants.txt)
  echo "::warning::$(echo "$deferred" | wc -l) of $mutants mutants exceed the queue's $MAX_SHARDS shards and are left to the nightly full run"
  echo "$deferred" | sed 's/^/deferred: /'
fi
{
  echo "mutants=$mutants"
  echo "total=$total"
  if [ "$shards" -gt 0 ]; then
    echo "shards=[$(seq -s, 0 $((shards - 1)))]"
  else
    echo "shards=[]"
  fi
} >> "$GITHUB_OUTPUT"
