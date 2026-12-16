#!/usr/bin/env bash
# Lists what the Linux repository changed in the copied files since the pinned commit.
#
#   tools/upstream-diff.sh [-p] [--local] [repo] [ref]
#
#   repo     path to a screepy checkout (default: ../screepy, or $SCREEPY_UPSTREAM)
#   ref      upstream revision to compare with (default: main)
#   -p       full patch instead of a summary
#   --local  show how each local copy differs from the pinned upstream file instead
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
patch=0
local_mode=0
args=()
for a in "$@"; do
  case "$a" in
    -p) patch=1 ;;
    --local) local_mode=1 ;;
    -h | --help)
      sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) args+=("$a") ;;
  esac
done
repo=${args[0]:-${SCREEPY_UPSTREAM:-$here/../screepy}}
ref=${args[1]:-main}

pin=$(sed -n 's/^Commit: `\([0-9a-f]*\)`.*/\1/p' "$here/UPSTREAM.md")
if [ -z "$pin" ]; then
  echo "upstream-diff: no pinned commit in UPSTREAM.md" >&2
  exit 1
fi
if ! git -C "$repo" cat-file -e "$pin^{commit}" 2>/dev/null; then
  echo "upstream-diff: $repo does not contain $pin" >&2
  exit 1
fi

if [ "$local_mode" = 1 ]; then
  while read -r theirs ours; do
    [ -n "$theirs" ] || continue
    if [ "$patch" = 1 ]; then
      git -C "$repo" show "$pin:$theirs" | diff -u --label "upstream/$theirs" --label "$ours" - "$here/$ours" || true
    else
      n=$(git -C "$repo" show "$pin:$theirs" | diff - "$here/$ours" | grep -c '^[<>]' || true)
      printf '%6s  %s\n' "$n" "$ours"
    fi
  done <"$here/tools/upstream-files.txt"
  exit 0
fi

files=()
while read -r theirs _; do
  [ -n "$theirs" ] && files+=("$theirs")
done <"$here/tools/upstream-files.txt"

echo "upstream $pin..$ref in $repo"
if [ "$patch" = 1 ]; then
  git -C "$repo" --no-pager diff "$pin" "$ref" -- "${files[@]}"
else
  git -C "$repo" --no-pager log --oneline "$pin..$ref" -- "${files[@]}"
  git -C "$repo" --no-pager diff --stat "$pin" "$ref" -- "${files[@]}"
fi
