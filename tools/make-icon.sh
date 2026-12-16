#!/usr/bin/env bash
# Renders assets/logo/AppIcon.svg to assets/logo/AppIcon.png (1024 x 1024).
# AppIcon.svg is the Linux logo (assets/logo/screepy.svg, same path data) on the
# rounded tile macOS icons use: 824 x 824 inside a 1024 canvas. The PNG is
# committed; tools/bundle.sh turns it into AppIcon.icns with sips and iconutil.
#
# Needs resvg (https://github.com/linebender/resvg), for example
#   nix shell nixpkgs#resvg -c tools/make-icon.sh
set -euo pipefail
cd "$(dirname "$0")/.."
resvg --width 1024 --height 1024 assets/logo/AppIcon.svg assets/logo/AppIcon.png
resvg --width 18 --height 18 assets/logo/screepy-symbolic.svg assets/logo/MenuBarTemplate.png
resvg --width 36 --height 36 assets/logo/screepy-symbolic.svg assets/logo/MenuBarTemplate@2x.png
echo "assets/logo/AppIcon.png assets/logo/MenuBarTemplate.png assets/logo/MenuBarTemplate@2x.png"
