#!/usr/bin/env bash
# Fork-only (docs/UPSTREAM-SYNC.md): merge upstream formbook into this fork and check that the judge layer still works.
#
#   bash .github/scripts/upstream-sync.sh            fetch; if behind, merge, then run the gates
#   bash .github/scripts/upstream-sync.sh --check    fetch and report only
#   bash .github/scripts/upstream-sync.sh --gates    run the gates on the current tree (after a merge made by hand)
#
# Exit codes: 0 up to date or merged and gates passed; 10 (--check) upstream has new commits; 2 the merge conflicted
# (aborted, tree unchanged); 3 a gate failed after a clean merge (merge undone); 1 anything else (fetch failed, the
# working tree has uncommitted changes, bad arguments).
#
# Environment: UPSTREAM_URL (default https://github.com/davidawad/formbook.git), UPSTREAM_BRANCH (default master).
# When set, GITHUB_STEP_SUMMARY receives the report as markdown and GITHUB_OUTPUT receives merged=, workflows_changed=.
set -euo pipefail

UPSTREAM_URL=${UPSTREAM_URL:-https://github.com/davidawad/formbook.git}
UPSTREAM_BRANCH=${UPSTREAM_BRANCH:-master}
REF="refs/remotes/upstream/$UPSTREAM_BRANCH"
MANIFEST=tools/fb/Cargo.toml
FB=tools/fb/target/release/fb

mode=merge
case "${1:-}" in
  "") ;;
  --check) mode=check ;;
  --gates) mode=gates ;;
  -h | --help)
    sed -n '2,13p' "$0"
    exit 0
    ;;
  *)
    echo "usage: upstream-sync.sh [--check | --gates]" >&2
    exit 1
    ;;
esac

cd "$(git rev-parse --show-toplevel)"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# a line of the report: stdout, and the job summary when running in GitHub Actions
say() {
  printf '%s\n' "$*"
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then printf '%s\n' "$*" >> "$GITHUB_STEP_SUMMARY"; fi
}
output() {
  if [ -n "${GITHUB_OUTPUT:-}" ]; then printf '%s\n' "$1" >> "$GITHUB_OUTPUT"; fi
}

# the commands that reproduce this run on a maintainer's machine
local_steps() {
  say ""
  say "To do this locally, from a clean checkout of this fork's master:"
  say ""
  say '```sh'
  say "git fetch $UPSTREAM_URL $UPSTREAM_BRANCH:$REF"
  say "git merge $REF            # resolve any conflicts, then commit"
  say "bash .github/scripts/upstream-sync.sh --gates"
  say "git push origin HEAD:master"
  say '```'
}

# the alias of the court whose folder holds <path> in <rev> (the nearest court.json above it), else the path itself
court_of() {
  local rev=$1 dir
  dir=$(dirname "$2")
  while [ "$dir" != "." ] && [ "$dir" != "/" ]; do
    if git cat-file -e "$rev:$dir/court.json" 2> /dev/null; then
      git show "$rev:$dir/court.json" > "$work/c.json"
      jq -r '.alias // empty' "$work/c.json" > "$work/alias" 2> /dev/null || : > "$work/alias"
      if [ -s "$work/alias" ]; then
        printf '%s\t%s\n' "$(cat "$work/alias")" "$dir"
        return
      fi
    fi
    dir=$(dirname "$dir")
  done
  printf '?\t%s\n' "$(dirname "$2")"
}

# the gates: the judge layer still builds, its tests pass, and every judge court's check runs (exit 1 = known conflicts)
gates() {
  local alias rc failed=0
  say ""
  say "### Gates"
  if cargo build --release --manifest-path "$MANIFEST" > "$work/build.log" 2>&1; then
    say "- PASS fb build"
  else
    say "- FAIL fb build (\`cargo build --release --manifest-path $MANIFEST\`)"
    tail -n 40 "$work/build.log" >&2
    return 1
  fi
  if cargo test --release --manifest-path "$MANIFEST" judges > "$work/test.log" 2>&1; then
    say "- PASS cargo test judges: $(grep -E '^test result' "$work/test.log" | tail -n 1)"
  else
    say "- FAIL cargo test judges (\`cargo test --release --manifest-path $MANIFEST judges\`)"
    tail -n 60 "$work/test.log" >&2
    failed=1
  fi
  if ! "$FB" judges sources > "$work/sources" 2> "$work/sources.err"; then
    say "- FAIL fb judges sources: $(head -c 300 "$work/sources.err")"
    return 1
  fi
  while IFS=$'\t' read -r alias _; do
    [ -n "$alias" ] || continue
    rc=0
    "$FB" judges check "$alias" > "$work/check-$alias.log" 2>&1 || rc=$?
    case $rc in
      0) say "- PASS fb judges check $alias" ;;
      1) say "- PASS fb judges check $alias (exit 1: known judge/layout conflicts, listed by the command)" ;;
      *)
        say "- FAIL fb judges check $alias (exit $rc)"
        tail -n 30 "$work/check-$alias.log" >&2
        failed=1
        ;;
    esac
  done < "$work/sources"
  return "$failed"
}

if [ "$mode" = gates ]; then
  say "## Judge-layer gates on $(git rev-parse --short HEAD)"
  if gates; then exit 0; else exit 3; fi
fi

if [ "$mode" = merge ] && { ! git diff --quiet || ! git diff --cached --quiet; }; then
  echo "upstream-sync: the working tree has uncommitted changes; commit or stash them first" >&2
  exit 1
fi

if ! git fetch --quiet --no-tags "$UPSTREAM_URL" "+$UPSTREAM_BRANCH:$REF"; then
  say "## Upstream sync: FAILED to fetch $UPSTREAM_URL $UPSTREAM_BRANCH"
  exit 1
fi

head_before=$(git rev-parse HEAD)
upstream=$(git rev-parse "$REF")
behind=$(git rev-list --count "HEAD..$REF")
say "## Upstream sync: $UPSTREAM_URL $UPSTREAM_BRANCH @ ${upstream:0:8}"
say ""
if [ "$behind" -eq 0 ]; then
  say "Up to date: this branch already contains every upstream commit."
  output "merged=false"
  output "workflows_changed=false"
  exit 0
fi
say "**$behind upstream commit(s)** not yet in this branch (newest first, up to 20):"
say ""
git log --max-count=20 --format='- %h %s' "HEAD..$REF" > "$work/log"
while IFS= read -r line; do say "$line"; done < "$work/log"

# what upstream changed since the last common commit
base=$(git merge-base HEAD "$REF")
git diff --name-status --no-renames "$base" "$REF" > "$work/changes"

say ""
say "### New courts"
: > "$work/new-courts"
while IFS=$'\t' read -r st path; do
  case "$st:$path" in
    A:courts/*/court.json)
      git show "$REF:$path" > "$work/court.json"
      if jq -r '"\(.alias // "?")\t\(.name // "?")"' "$work/court.json" > "$work/court.tsv" 2> /dev/null; then
        IFS=$'\t' read -r alias name < "$work/court.tsv"
      else
        alias="?" name="(court.json does not parse)"
      fi
      printf -- '- %s: %s (%s)\n' "$alias" "$name" "$(dirname "$path")" >> "$work/new-courts"
      ;;
  esac
done < "$work/changes"
if [ -s "$work/new-courts" ]; then
  while IFS= read -r line; do say "$line"; done < "$work/new-courts"
else
  say "None."
fi

say ""
say "### New document types"
: > "$work/new-types"
while IFS=$'\t' read -r st path; do
  case "$st:$path" in
    A:courts/*/typst/main.typ)
      IFS=$'\t' read -r alias cdir < <(court_of "$REF" "$path")
      doc=$(dirname "$(dirname "$path")")
      rel=${doc#"$cdir"}
      rel=${rel#/}
      printf -- '- %s: %s\n' "$alias" "${rel:-. (court root)}" >> "$work/new-types"
      ;;
  esac
done < "$work/changes"
if [ -s "$work/new-types" ]; then
  while IFS= read -r line; do say "$line"; done < "$work/new-types"
else
  say "None."
fi

say ""
say "### Courts whose rules.md changed"
: > "$work/rules"
while IFS=$'\t' read -r st path; do
  case "$path" in
    courts/*/rules.md)
      rev=$REF
      [ "$st" = D ] && rev=$base
      IFS=$'\t' read -r alias cdir < <(court_of "$rev" "$path")
      how=changed
      [ "$st" = A ] && how=added
      [ "$st" = D ] && how=deleted
      printf -- '- %s (%s %s)\n' "$alias" "$how" "$path" >> "$work/rules"
      ;;
  esac
done < "$work/changes"
if [ -s "$work/rules" ]; then
  while IFS= read -r line; do say "$line"; done < "$work/rules"
else
  say "None."
fi

tools_n=$(awk -F'\t' '$2 ~ /^tools\// {n++} END {print n + 0}' "$work/changes")
lib_n=$(awk -F'\t' '$2 ~ /^lib\// {n++} END {print n + 0}' "$work/changes")
wf_n=$(awk -F'\t' '$2 ~ /^\.github\/workflows\// {n++} END {print n + 0}' "$work/changes")
say ""
say "### Tooling"
say "- tools/: $([ "$tools_n" -gt 0 ] && echo "changed ($tools_n files)" || echo unchanged)"
say "- lib/: $([ "$lib_n" -gt 0 ] && echo "changed ($lib_n files)" || echo unchanged)"
say "- .github/workflows/: $([ "$wf_n" -gt 0 ] && echo "changed ($wf_n files): pushing this merge needs a token with the workflow scope (docs/UPSTREAM-SYNC.md)" || echo unchanged)"
output "workflows_changed=$([ "$wf_n" -gt 0 ] && echo true || echo false)"

if [ "$mode" = check ]; then
  output "merged=false"
  exit 10
fi

say ""
if ! git merge --no-edit -m "Merge upstream formbook $UPSTREAM_BRANCH (${upstream:0:8})" "$REF" > "$work/merge.log" 2>&1; then
  git diff --name-only --diff-filter=U > "$work/conflicts" || true
  say "### Merge CONFLICT: not merged"
  if [ -s "$work/conflicts" ]; then
    say "Conflicted files:"
    while IFS= read -r f; do say "- $f"; done < "$work/conflicts"
  else
    say "git merge failed without conflicted files:"
    say '```'
    while IFS= read -r line; do say "$line"; done < "$work/merge.log"
    say '```'
  fi
  if git rev-parse -q --verify MERGE_HEAD > /dev/null; then git merge --abort; fi
  say ""
  say "The merge was aborted; the branch is unchanged."
  local_steps
  output "merged=false"
  exit 2
fi
say "Merged cleanly as $(git rev-parse --short HEAD)."

if ! gates; then
  git reset --quiet --hard "$head_before"
  say ""
  say "### A gate FAILED: the merge was undone (back at ${head_before:0:8})."
  local_steps
  output "merged=false"
  exit 3
fi
say ""
say "All gates passed."
output "merged=true"
exit 0
