#!/usr/bin/env bash
# word-roundtrip.sh: prove `fb word` loses nothing. For each usage/INPUT-<id>.md of each doc folder given:
#   1. fb word starter --sample INPUT   (markdown -> the Word file a person fills in)
#   2. fb word format                   (that Word file -> the court's formatted Word file and its PDF)
#   3. fb render --engine docx INPUT    (the same filing straight from the markdown)
# and compare 2 with 3: the same page count and the same words in the same order. A doc folder with no docx/ is
# skipped. Exit 1 when any sample differs.
# Usage: tools/word-roundtrip.sh <doc-dir>...
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
export FB_ROOT="$ROOT"
FB=${FB:-"$ROOT/tools/fb/target/release/fb"}
[ -x "$FB" ] || cargo build -q --release --manifest-path "$ROOT/tools/fb/Cargo.toml"
TMP=$(mktemp -d "${TMPDIR:-/tmp}/word-roundtrip.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

words() { pdftotext "$1" - 2>/dev/null | tr '\240\r' '  ' | tr -s ' \n\t' '\n\n\n' | sed '/^$/d'; }

pass=0 bad=0 skip=0 n=0
for dir in "$@"; do
  dir=$(cd "$dir" && pwd)
  [ -d "$dir/docx" ] || { printf 'SKIP %s (no docx/)\n' "${dir#"$ROOT"/}"; skip=$((skip + 1)); continue; }
  court=$dir
  while [ ! -f "$court/court.json" ] && [ "$court" != "$ROOT" ]; do court=$(dirname "$court"); done
  alias=$(jq -r .alias "$court/court.json")
  for input in "$dir"/usage/INPUT-*.md; do
    [ -f "$input" ] || continue
    n=$((n + 1))
    id=$(basename "$input" .md); id=${id#INPUT-}
    if [ "$dir" = "$court" ]; then dt=${id%-[0-9]*}; else dt=$(basename "$dir"); fi
    ctx="${dir#"$ROOT"/} $id"
    w="$TMP/$n"; mkdir -p "$w"
    if ! "$FB" word starter "$alias" "$dt" "$w/starter.docx" --sample "$input" >"$w/log" 2>&1 ||
       ! "$FB" word format "$alias" "$dt" "$w/starter.docx" "$w/out.docx" >>"$w/log" 2>&1; then
      printf 'FAIL %s: fb word failed\n' "$ctx"; sed 's/^/    /' "$w/log" | tail -8; bad=$((bad + 1)); continue
    fi
    if ! "$FB" render --engine docx "$dir" "usage/INPUT-$id.md" "$w/ref.docx.pdf" >>"$w/log" 2>&1; then
      printf 'SKIP %s: the markdown itself does not render\n' "$ctx"; skip=$((skip + 1)); continue
    fi
    a=$(pdfinfo "$w/ref.docx.pdf" | awk '/^Pages:/{print $2}')
    b=$(pdfinfo "$w/out.pdf" | awk '/^Pages:/{print $2}')
    words "$w/ref.docx.pdf" > "$w/ref.txt"
    words "$w/out.pdf" > "$w/out.txt"
    if [ "$a" = "$b" ] && cmp -s "$w/ref.txt" "$w/out.txt"; then
      printf 'PASS %s (%s pages)\n' "$ctx" "$a"; pass=$((pass + 1))
    else
      printf 'DIFF %s: pages %s -> %s\n' "$ctx" "$a" "$b"
      diff "$w/ref.txt" "$w/out.txt" | head -6 | sed 's/^/    /' || true
      bad=$((bad + 1))
    fi
  done
done
printf 'RESULT: %d pass, %d differ or fail, %d skipped\n' "$pass" "$bad" "$skip"
[ "$bad" -eq 0 ]
