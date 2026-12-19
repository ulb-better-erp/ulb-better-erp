#!/usr/bin/env bash
# Checks of the release workflow (okf/ops/release.md) that need only the
# GitHub API, moved out of release.yml so that the workflow stays short
# (shared-files check, #594). Needs GH_TOKEN and GITHUB_REPOSITORY.
#   prepare <sha>                    CI Gate green on <sha>; the newest daily
#                                    full run on <sha> green; no nightly issue
#                                    open (okf/ops/way-of-working.md).
#   mutation-evidence <parent> <pr>  prints "success" when mutation.yml ran
#                                    green on <parent> on main, or every
#                                    "Mutation (release pull request)" job of
#                                    the newest ci.yml run on <pr> succeeded
#                                    (a skipped job is no proof); else "none".
#   only-release-files               HEAD changes nothing but VERSION,
#                                    CHANGELOG.md and changes/: only then does
#                                    the parent stand for this commit.
set -euo pipefail
repo="repos/$GITHUB_REPOSITORY"

prepare() {
  local sha=$1 conclusion runs latest title open
  conclusion=$(gh api "$repo/commits/$sha/check-runs?check_name=CI%20Gate&per_page=100" \
    --jq '[.check_runs[] | .conclusion] | if any(. == "success") then "success" else (first // "none") end')
  if [ "$conclusion" != "success" ]; then
    echo "::error::CI Gate on $sha is '$conclusion', not success."; exit 1
  fi
  runs=$(gh api "$repo/actions/workflows/mutation.yml/runs?branch=main&head_sha=$sha&status=completed&per_page=100" \
    --jq '[.workflow_runs[] | select(.event == "schedule" or .event == "workflow_dispatch")]')
  latest=$(echo "$runs" | jq -r 'sort_by(.created_at) | last | .conclusion // "none"')
  if [ "$latest" != "success" ]; then
    echo "::error::The newest daily full run on $sha is '$latest', not success. Run mutation.yml by hand on main and release after it is green."; exit 1
  fi
  for title in "Nightly mutation run failed before the gate" "Mutation floor missed on main"; do
    open=$(gh api -X GET search/issues -f q="repo:$GITHUB_REPOSITORY is:issue is:open in:title \"$title\"" \
      --jq "[.items[] | select(.title == \"$title\")] | length")
    if [ "$open" != "0" ]; then
      echo "::error::The nightly issue \"$title\" is open; fix it before a release."; exit 1
    fi
  done
  # A release goes only when every criterion of its scope is tested
  # (okf/requirements/acceptance.md); previews of main need no release.
  git ls-files > "${RUNNER_TEMP:-/tmp}/tracked.txt"
  cargo xtask release-scope "${RUNNER_TEMP:-/tmp}/tracked.txt"
}

mutation_evidence() {
  local parent=$1 pr_sha=$2 runs run_id
  runs=$(gh api "$repo/actions/workflows/mutation.yml/runs?status=success&head_sha=$parent&per_page=100" \
    --jq '[.workflow_runs[] | select(.head_branch == "main")] | length')
  if [ "$runs" != "0" ]; then
    echo success; return
  fi
  if [ -n "$pr_sha" ]; then
    run_id=$(gh api "$repo/actions/workflows/ci.yml/runs?head_sha=$pr_sha&event=pull_request&per_page=100" \
      --jq '[.workflow_runs[]] | sort_by(.created_at) | last | .id // empty')
    if [ -n "$run_id" ]; then
      gh api "$repo/actions/runs/$run_id/jobs?per_page=100" \
        --jq '[.jobs[] | select(.name | startswith("Mutation (release pull request)"))] | if length > 0 and all(.[]; .conclusion == "success") then "success" else "none" end'
      return
    fi
  fi
  echo none
}

only_release_files() {
  if git diff --no-renames --name-only HEAD^ HEAD | grep -qvE '^(VERSION|CHANGELOG\.md|changes/.*)$'; then
    echo "::error::The release commit changes more than VERSION, CHANGELOG.md and changes/."; exit 1
  fi
}

case "${1:-}" in
  prepare) prepare "${2:?sha}" ;;
  mutation-evidence) mutation_evidence "${2:?parent}" "${3-}" ;;
  only-release-files) only_release_files ;;
  *) echo "usage: $0 prepare <sha> | mutation-evidence <parent> <pr-sha> | only-release-files" >&2; exit 2 ;;
esac
