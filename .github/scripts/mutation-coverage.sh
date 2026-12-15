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
cargo test --workspace --lib --bins --tests --no-fail-fast || true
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
jq -r 'select(.reason == "compiler-artifact" and .profile.test and .executable != null) | .executable' messages.json |
while read -r exe; do
  dir="$PROFILES/$(basename "$exe")"
  ls "$dir"/*.profraw > /dev/null 2>&1 || continue
  # A failed export leaves no functions.tsv: the map then runs this
  # program for every mutant of its package instead of trusting a part.
  if "$llvm/llvm-profdata" merge -sparse "$dir"/*.profraw -o "$dir/merged.profdata" &&
    "$llvm/llvm-cov" export --format=text --skip-expansions --instr-profile="$dir/merged.profdata" "$exe" "${objects[@]}" |
    jq -r '.data[0].functions[] | (.regions | map(select(.[5] == 0))) as $own | select($own | length > 0)
      | [.filenames[0], ($own | map(.[0]) | min), ($own | map(.[2]) | max), (if .count > 0 then 1 else 0 end)] | @tsv' > "$dir/functions.part"; then
    mv "$dir/functions.part" "$dir/functions.tsv"
  else
    echo "::warning::no coverage export for $(basename "$exe"); it runs for every mutant"
  fi
done
