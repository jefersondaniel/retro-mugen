#!/usr/bin/env bash
# Packages the Android app with a game inside: the APK holds the program for 32-bit and 64-bit
# ARM and a copy of the game's files.
#
# Usage: scripts/package-android-app.sh <game folder> <app.apk> [option of `cargo rge apk` ...]
#
# The game folder is the one that holds data/mugen.cfg, packed by retro-mugen-packer. Give each
# game an app of its own, or it replaces the app already installed:
#   scripts/package-android-app.sh ~/games/MyGame-packed MyGame.apk \
#     --app-id com.example.mygame --label "My Game"
#
# It needs the Android SDK and NDK, a JDK, the Rust targets thumbv7neon-linux-androideabi and
# aarch64-linux-android, and rge-cli at the version of rge-engine in Cargo.lock. The app is signed
# with this computer's development key.
set -euo pipefail

die() {
  echo "package-android-app: $*" >&2
  exit 1
}

[ "$#" -ge 2 ] || die "usage: scripts/package-android-app.sh <game folder> <app.apk> [option ...]"
game="$(cd "$1" && pwd)" || die "no folder at $1"
[ -f "$game/data/mugen.cfg" ] || die "$game holds no data/mugen.cfg"
mkdir -p "$(dirname "$2")"
app="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
shift 2

root="$(cd "$(dirname "$0")/.." && pwd)"
# The content root named in crates/retro-mugen/Cargo.toml.
staged="$root/target/android-game"
case "$game/" in
  "$staged"/*) die "the game folder can't be $staged, which is replaced" ;;
esac
rm -rf "$staged"
mkdir -p "$staged"

folders=()
for folder in "$game"/*/; do
  name="$(basename "$folder")"
  cp -R "$game/$name" "$staged/$name"
  folders+=(--assets "$name")
done

# The licences that must go with every copy of the program.
fonts="$root/crates/retro-mugen-engine-host/fonts"
mkdir -p "$staged/licences"
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.md" "$fonts"/*-LICENSE.txt "$staged/licences/"
folders+=(--assets licences)

cd "$root"
cargo rge apk -p retro-mugen --release "${folders[@]}" --out "$app" "$@"
echo "package-android-app: $app"
