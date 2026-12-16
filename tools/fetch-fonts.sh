#!/usr/bin/env bash
# Fetches the fonts that ship inside Screepy from their official releases and
# checks them against pinned SHA-256 sums. The files in assets/fonts/ are
# committed; this script records where they come from and can rebuild or
# verify them.
#
#   tools/fetch-fonts.sh          download, verify, write assets/fonts/
#   tools/fetch-fonts.sh --check  verify the committed files only (no network)
#
# Inter: https://github.com/rsms/inter (SIL OFL 1.1)
# JetBrains Mono: https://github.com/JetBrains/JetBrainsMono (SIL OFL 1.1)
set -euo pipefail

cd "$(dirname "$0")/.."
OUT=assets/fonts

INTER_URL=https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip
INTER_SHA=9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e
MONO_URL=https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip
MONO_SHA=6f6376c6ed2960ea8a963cd7387ec9d76e3f629125bc33d1fdcd7eb7012f7bbf

sha() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$@"
  else
    shasum -a 256 "$@"
  fi
}

check() {
  (cd "$OUT" && sha -c SHA256SUMS)
}

if [ "${1:-}" = "--check" ]; then
  check
  exit 0
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

fetch() {
  local url=$1 want=$2 file=$3
  curl -fsSL -o "$file" "$url"
  local got
  got=$(sha "$file" | cut -d' ' -f1)
  if [ "$got" != "$want" ]; then
    echo "fetch-fonts: $url has SHA-256 $got, expected $want" >&2
    exit 1
  fi
}

fetch "$INTER_URL" "$INTER_SHA" "$TMP/inter.zip"
fetch "$MONO_URL" "$MONO_SHA" "$TMP/mono.zip"
mkdir -p "$TMP/inter" "$TMP/mono" "$OUT"
unzip -q "$TMP/inter.zip" 'extras/ttf/Inter-Regular.ttf' 'extras/ttf/Inter-SemiBold.ttf' \
  'extras/ttf/Inter-Bold.ttf' LICENSE.txt -d "$TMP/inter"
unzip -q "$TMP/mono.zip" 'fonts/ttf/JetBrainsMono-Regular.ttf' OFL.txt AUTHORS.txt -d "$TMP/mono"

cp "$TMP"/inter/extras/ttf/Inter-{Regular,SemiBold,Bold}.ttf "$OUT/"
cp "$TMP/inter/LICENSE.txt" "$OUT/Inter-LICENSE.txt"
cp "$TMP/mono/fonts/ttf/JetBrainsMono-Regular.ttf" "$OUT/"
cp "$TMP/mono/OFL.txt" "$OUT/JetBrainsMono-OFL.txt"
cp "$TMP/mono/AUTHORS.txt" "$OUT/JetBrainsMono-AUTHORS.txt"

if [ -f "$OUT/SHA256SUMS" ]; then
  check
else
  (cd "$OUT" && sha Inter-*.ttf JetBrainsMono-Regular.ttf Inter-LICENSE.txt \
    JetBrainsMono-OFL.txt JetBrainsMono-AUTHORS.txt >SHA256SUMS)
  echo "fetch-fonts: wrote $OUT/SHA256SUMS"
fi
