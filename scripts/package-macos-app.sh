#!/usr/bin/env bash
# Makes the macOS app, which has an icon and opens with a double-click, out of the program.
#
# Usage: scripts/package-macos-app.sh <program> <folder>
#
# It writes retro-mugen.app in the folder, and beside it retro-mugen, a link to the program inside,
# for starting it from a terminal. It runs on macOS only, whose codesign it needs. The signature is
# no developer's: Apple silicon runs no program without one of some kind.
set -euo pipefail

[ "$#" -eq 2 ] || { echo "usage: scripts/package-macos-app.sh <program> <folder>" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
app="$2/retro-mugen.app"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"

[ -f "$1" ] && [ ! -L "$1" ] || { echo "package-macos-app: no program at $1" >&2; exit 1; }
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# Apple takes numbers only, so a pre-release's ending is left out.
sed "s/@VERSION@/${version%%-*}/" "$root/crates/retro-mugen/macos/Info.plist" >"$app/Contents/Info.plist"
cp "$root/crates/retro-mugen/icons/retro-mugen.icns" "$app/Contents/Resources/"
cp "$1" "$app/Contents/MacOS/retro-mugen"
chmod 755 "$app/Contents/MacOS/retro-mugen"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -sfn retro-mugen.app/Contents/MacOS/retro-mugen "$2/retro-mugen"
echo "package-macos-app: $app"
