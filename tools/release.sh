#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"

if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
  echo "release: this script runs on macOS on Apple Silicon" >&2
  exit 1
fi

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
tag=${1:-v$version}
if [ "$tag" != "v$version" ]; then
  echo "release: the tag $tag does not match version $version in Cargo.toml" >&2
  exit 1
fi
if ! grep -q "^## $version " CHANGELOG.md; then
  echo "release: CHANGELOG.md has no section for $version" >&2
  exit 1
fi

export SCREEPY_DIST=dist/release
app=$SCREEPY_DIST/Screepy.app
name=Screepy-$version-arm64.zip
zip=dist/$name
cask=dist/screepy.rb

tools/bundle.sh --no-register
SCREEPY_SIGN_IDENTITY=- tools/sign.sh "$app"
codesign --verify --deep --strict "$app"

archs=$(lipo -archs "$app/Contents/MacOS/screepy")
if [ "$archs" != arm64 ]; then
  echo "release: the binary is built for $archs, not arm64" >&2
  exit 1
fi
built=$("$app/Contents/MacOS/screepy" --version)
if [ "$built" != "screepy $version" ]; then
  echo "release: the binary says \"$built\", expected \"screepy $version\"" >&2
  exit 1
fi
for file in man/man1/screepy.1 completions/screepy.bash completions/_screepy completions/screepy.fish AppIcon.icns; do
  if [ ! -s "$app/Contents/Resources/$file" ]; then
    echo "release: $file is missing from the bundle" >&2
    exit 1
  fi
done

rm -f "$zip" "$zip.sha256" "$cask"
ditto -c -k --norsrc --noextattr --keepParent "$app" "$zip"
(cd dist && shasum -a 256 "$name" >"$name.sha256")
sum=$(cut -d ' ' -f 1 "$zip.sha256")

sed -e "s/^  version \".*\"$/  version \"$version\"/" \
  -e "s/^  sha256 \".*\"$/  sha256 \"$sum\"/" \
  packaging/homebrew/Casks/screepy.rb >"$cask"
if [ -n "${SCREEPY_CASK_URL:-}" ]; then
  sed -i '' -e "s|^  url \".*\"$|  url \"$SCREEPY_CASK_URL\"|" "$cask"
fi
if ! grep -q "^  sha256 \"$sum\"$" "$cask"; then
  echo "release: could not write the checksum into $cask" >&2
  exit 1
fi

echo "$zip"
echo "$zip.sha256 ($sum)"
echo "$cask"
