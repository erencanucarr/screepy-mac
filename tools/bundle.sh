#!/usr/bin/env bash
# Builds dist/Screepy.app from the workspace. macOS only.
#
#   tools/bundle.sh [--debug] [--example NAME] [--no-build] [--no-register]
#
#   --debug          use the debug profile instead of release
#   --example NAME   bundle an example (a spike) as the app executable instead of the screepy binary
#   --no-build       reuse what cargo built earlier
#   --no-register    do not tell LaunchServices about the bundle
#
# Sign the result with tools/sign.sh.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
profile=release
example=
build=1
register=1
while [ $# -gt 0 ]; do
  case "$1" in
    --debug) profile=debug ;;
    --example)
      example=${2:?--example needs a name}
      shift
      ;;
    --no-build) build=0 ;;
    --no-register) register=0 ;;
    -h | --help)
      sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "bundle: unknown option $1" >&2
      exit 2
      ;;
  esac
  shift
done

if [ "$(uname -s)" != Darwin ]; then
  echo "bundle: this script runs on macOS" >&2
  exit 1
fi

cd "$here"
flags=(-p screepy-mac)
[ "$profile" = release ] && flags+=(--release)
if [ -n "$example" ]; then
  flags+=(--example "$example")
  binary=target/$profile/examples/$example
else
  flags+=(--bin screepy)
  binary=target/$profile/screepy
fi
[ "$build" = 1 ] && cargo build --locked "${flags[@]}"

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
app=${SCREEPY_DIST:-dist}/Screepy.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/screepy"
cp bundle/Info.plist "$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $version" "$app/Contents/Info.plist"
if iconset=$(mktemp -d)/AppIcon.iconset && mkdir -p "$iconset"; then
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/logo/AppIcon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size * 2))" "$((size * 2))" assets/logo/AppIcon.png \
      --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns" ||
    echo "bundle: iconutil failed, the bundle has no icon" >&2
  rm -rf "$(dirname "$iconset")"
fi
mkdir -p "$app/Contents/Resources/Fonts"
cp assets/fonts/Inter-LICENSE.txt assets/fonts/JetBrainsMono-OFL.txt \
  assets/fonts/JetBrainsMono-AUTHORS.txt "$app/Contents/Resources/Fonts/"
if [ -z "$example" ]; then
  mkdir -p "$app/Contents/Resources/man/man1" "$app/Contents/Resources/completions"
  "$binary" manpage "$app/Contents/Resources/man/man1"
  "$binary" completions bash >"$app/Contents/Resources/completions/screepy.bash"
  "$binary" completions zsh >"$app/Contents/Resources/completions/_screepy"
  "$binary" completions fish >"$app/Contents/Resources/completions/screepy.fish"
fi
plutil -lint "$app/Contents/Info.plist" >/dev/null
lsregister=/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Versions/A/Support/lsregister
if [ "$register" = 1 ] && [ -x "$lsregister" ]; then
  "$lsregister" -f "$(cd "$app" && pwd)" ||
    echo "bundle: lsregister failed, notifications may show a blank icon" >&2
fi
echo "$app ($version, $profile${example:+, example $example})"
