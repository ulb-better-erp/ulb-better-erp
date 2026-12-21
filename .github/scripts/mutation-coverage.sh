#!/usr/bin/env bash
# Coverage of every test program for the test map of the mutation run
# (.github/workflows/mutation.yml, job test-map; okf/ops/ci.md). Each test
# program writes its profile into a folder named after its executable; the
# export lists every function coverage knows, with 1 if the program ran it.
# Writes messages.json and profiles/ for `cargo xtask test-map`.
set -uo pipefail
source <(cargo llvm-cov show-env --export-prefix)
export PROFILES="$PWD/profiles"
cat > "$RUNNER_TEMP/profile-runner" <<'EOF'
#!/bin/sh
dir="$PROFILES/$(basename "$1")"
mkdir -p "$dir"
LLVM_PROFILE_FILE="$dir/%p-%m.profraw" prlimit --as=4294967296 -- "$@"
status=$?
echo "$status" >> "$dir/exit"
exit "$status"
EOF
chmod +x "$RUNNER_TEMP/profile-runner"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$RUNNER_TEMP/profile-runner"
cargo test --workspace --lib --bins --tests --no-run --message-format=json > messages.json || exit 1
# Every test program as a process of its own, as many at once as the runner
# has cores (`cargo test` runs them one after the other: 7 of the 14 minutes
# the queue's job took on 2026-12-20, when it ran into its timeout). Each
# program starts as cargo would: in its package's folder, with
# CARGO_MANIFEST_DIR. Tests on other processes take other database copies
# (laravel's test slots, locked per process), so programs never share one.
# The largest programs start first, so no long one starts last.
jobs=$(nproc)
run_program() {
  local exe=$1 dir=$2 log start=$SECONDS
  log="$PROFILES/$(basename "$exe").log"
  mkdir -p "$PROFILES"
  if (cd "$dir" && CARGO_MANIFEST_DIR="$dir" "$RUNNER_TEMP/profile-runner" "$exe" > "$log" 2>&1); then
    echo "ok     $(basename "$exe") ($((SECONDS - start)) s)"
  else
    echo "FAILED $(basename "$exe") (it runs for every mutant of its package)"
    tail -n 40 "$log"
  fi
}
export -f run_program
jq -r 'select(.reason == "compiler-artifact" and .profile.test and .executable != null)
  | [.executable, (.manifest_path | rtrimstr("/Cargo.toml"))] | @tsv' messages.json |
  while IFS=$'\t' read -r exe dir; do printf '%s\t%s\t%s\n' "$(stat -c %s "$exe")" "$exe" "$dir"; done |
  sort -rn | cut -f2- | tr '\t' '\n' | xargs -d '\n' -n 2 -P "$jobs" bash -c 'run_program "$1" "$2"' _
# A test that commits rows outside its transaction and leaves them makes
# the next test on the same database copy fail, whichever program that is:
# with the programs side by side, which one meets them is chance, and the
# map with it (#667). Every copy ends with no row but the framework's own.
leftovers=0
base=${DATABASE_URL%/*}
name=${DATABASE_URL##*/}
for copy in $(psql "$DATABASE_URL" -Atc "SELECT datname FROM pg_database WHERE datname ~ '^${name}_(unit_)?[0-9]+$' ORDER BY 1"); do
  rows=$(psql "$base/$copy" -At <<'SQL'
SELECT table_name || ': ' || n FROM (
  SELECT table_name, (xpath('/row/n/text()', query_to_xml(format('SELECT count(*) AS n FROM %I.%I', table_schema, table_name), false, true, '')))[1]::text::bigint AS n
  FROM information_schema.tables
  WHERE table_schema = 'public' AND table_type = 'BASE TABLE' AND table_name NOT IN ('migrations', 'refreshed_database')
) counted WHERE n > 0 ORDER BY 1
SQL
  )
  if [ -n "$rows" ]; then
    leftovers=1
    echo "::error::test database $copy kept committed rows after the tests: $(echo "$rows" | paste -sd ', ')"
  fi
done
llvm="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin"
# A test may start a binary of the workspace (CARGO_BIN_EXE_*):
# its profile lands in the test's folder, so every binary is
# passed as an object too, or its functions stay unmapped.
objects=()
for bin in $(jq -r 'select(.reason == "compiler-artifact" and (.profile.test | not) and .executable != null) | .executable' messages.json); do
  objects+=(--object "$bin")
done
# Every function coverage knows, with 1 if this program
# executed it: a line in no known function runs every program.
# One export per program, as many at once as the runner has cores.
export llvm
export OBJECTS="${objects[*]}"
export_program() {
  local exe=$1 dir
  dir="$PROFILES/$(basename "$exe")"
  ls "$dir"/*.profraw > /dev/null 2>&1 || return 0
  # A failed export leaves no functions.tsv: the map then runs this
  # program for every mutant of its package instead of trusting a part.
  # shellcheck disable=SC2086 # OBJECTS holds `--object <path>` pairs
  if "$llvm/llvm-profdata" merge -sparse "$dir"/*.profraw -o "$dir/merged.profdata" &&
    "$llvm/llvm-cov" export --format=text --skip-expansions --instr-profile="$dir/merged.profdata" "$exe" $OBJECTS |
    jq -r '.data[0].functions[] | (.regions | map(select(.[5] == 0))) as $own | select($own | length > 0)
      | [.filenames[0], ($own | map(.[0]) | min), ($own | map(.[2]) | max), (if .count > 0 then 1 else 0 end)] | @tsv' > "$dir/functions.part"; then
    mv "$dir/functions.part" "$dir/functions.tsv"
  else
    echo "::warning::no coverage export for $(basename "$exe"); it runs for every mutant"
  fi
}
export -f export_program
jq -r 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable' messages.json |
  xargs -d '\n' -n 1 -P "$jobs" bash -c 'export_program "$1"' _
# Checked above; reported after the map is complete, for its log.
exit "$leftovers"
