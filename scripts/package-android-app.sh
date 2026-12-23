#!/usr/bin/env bash
# Packages the Android app with a game inside: the APK holds the program for 32-bit and 64-bit
# ARM and a copy of the game's files.
#
# Usage: scripts/package-android-app.sh <game folder> <app.apk>
#
# The game folder is the one that holds data/mugen.cfg, packed by retro-mugen-packer. It needs the
# Android SDK and NDK, a JDK, the Rust targets thumbv7neon-linux-androideabi and
# aarch64-linux-android, and rge-cli at the version of rge-engine in Cargo.lock.
#
# RETRO_MUGEN_ANDROID_VERSION_CODE is the app's version code, which must grow with each release
# (default 1).
#
# The app is signed with ANDROID_KEYSTORE, a keystore file, under ANDROID_KEYSTORE_PASSWORD. Its
# only key must have the same password. Without them it is signed with this computer's development
# key. Android installs an update only when both were signed with the same key.
set -euo pipefail

die() {
  echo "package-android-app: $*" >&2
  exit 1
}

[ "$#" -eq 2 ] || die "usage: scripts/package-android-app.sh <game folder> <app.apk>"
game="$(cd "$1" && pwd)" || die "no folder at $1"
[ -f "$game/data/mugen.cfg" ] || die "$game holds no data/mugen.cfg"
mkdir -p "$(dirname "$2")"
app="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"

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

cd "$root"
cargo rge apk -p retro-mugen --release "${folders[@]}" \
  --version-code "${RETRO_MUGEN_ANDROID_VERSION_CODE:-1}" --out "$app"

if [ -n "${ANDROID_KEYSTORE:-}" ]; then
  # Signing again replaces the development key's signature and keeps the APK's alignment.
  apksigner="$(find "${ANDROID_HOME:?}/build-tools" -name apksigner | sort -V | tail -n 1)"
  [ -n "$apksigner" ] || die "no apksigner under $ANDROID_HOME/build-tools"
  "$apksigner" sign --ks "$ANDROID_KEYSTORE" --ks-pass env:ANDROID_KEYSTORE_PASSWORD "$app"
  "$apksigner" verify --print-certs "$app"
  # A v4 signature file, which only installing over a cable reads.
  rm -f "$app.idsig"
fi
echo "package-android-app: $app"
