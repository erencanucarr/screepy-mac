#!/usr/bin/env bash
# Signs dist/Screepy.app with the hardened runtime. macOS only.
#
#   tools/sign.sh [app]
#
#   SCREEPY_SIGN_IDENTITY   code signing identity; default "-" (ad-hoc)
#
# TCC ties the Screen Recording grant to the signature. An ad-hoc signature changes with
# every build, so the grant is lost on each rebuild. For development create a self-signed
# code signing certificate once (Keychain Access > Certificate Assistant > Create a
# Certificate, type "Code Signing") and export its name:
#
#   export SCREEPY_SIGN_IDENTITY="Screepy Dev"
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
app=${1:-$here/${SCREEPY_DIST:-dist}/Screepy.app}
identity=${SCREEPY_SIGN_IDENTITY:--}

if [ "$(uname -s)" != Darwin ]; then
  echo "sign: this script runs on macOS" >&2
  exit 1
fi
if [ ! -d "$app" ]; then
  echo "sign: $app does not exist, run tools/bundle.sh first" >&2
  exit 1
fi

options=(--options runtime)
[ "${SCREEPY_SIGN_RUNTIME:-1}" = 0 ] && options=()
codesign --force --timestamp=none ${options[@]+"${options[@]}"} \
  --entitlements "$here/bundle/entitlements.plist" \
  --identifier dev.screepy.Screepy \
  --sign "$identity" "$app"
codesign --verify --strict --verbose=2 "$app"
codesign --display --requirements - "$app" 2>&1 | sed -n 's/^\(# \)\{0,1\}designated => /designated requirement: /p'
if [ "$identity" = - ]; then
  echo "sign: ad-hoc signature, the Screen Recording grant will not survive a rebuild" >&2
fi
