#!/usr/bin/env bash
# Packages the PlayStation Vita app. It holds the program and its licences: players copy their game
# to the memory card themselves.
#
# Usage: VITASDK=<VitaSDK folder> scripts/package-vita-app.sh <engine folder> <app.vpk> [option of Cargo ...]
#
# The engine folder is retro-game-engine's source, at the release that crates/retro-mugen-vita/Cargo.toml
# has of `rge-vita`. Its scripts/vita/install_sdk.sh installs the VitaSDK it is tested with, and the nightly
# Rust it needs is named in its scripts/vita/build.sh. Both work on x86-64 Linux only.
set -euo pipefail

die() {
  echo "package-vita-app: $*" >&2
  exit 1
}

[ "$#" -ge 2 ] || die "usage: VITASDK=<folder> scripts/package-vita-app.sh <engine folder> <app.vpk> [option ...]"
engine="$(cd "$1" && pwd)" || die "no folder at $1"
[ -x "$engine/scripts/vita/build.sh" ] || die "$engine isn't the engine's source: it has no scripts/vita/build.sh"
mkdir -p "$(dirname "$2")"
app="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
shift 2

root="$(cd "$(dirname "$0")/.." && pwd)"
program="$root/crates/retro-mugen-vita"
compiled="${CARGO_TARGET_DIR:-$program/target}"

# The program's own workspace starts from the game's lock file, so both use the same versions. Cargo
# adds the engine's crates to the copy.
cp "$root/Cargo.lock" "$program/Cargo.lock"
(cd "$program" && cargo metadata --format-version 1 "$@" >/dev/null)

"$engine/scripts/vita/build.sh" --game "$program" -- "$@"
cp "$compiled/vita/retro-mugen-vita.vpk" "$app"

# The licences that must go with every copy of the program. The engine's script adds
# THIRD-PARTY-NOTICES.txt, for the crates and libraries inside.
licences="$(mktemp -d)"
trap 'rm -rf "$licences"' EXIT
mkdir "$licences/licences"
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.md" "$root"/crates/retro-mugen-engine-host/fonts/*-LICENSE.txt \
  "$licences/licences/"
# THIRD-PARTY-NOTICES.txt tells players how to put their own build of pthread-embedded in the program, as
# its licence asks. Its last step runs the engine's script, which needs the lock file copied above.
cat >"$licences/licences/REBUILDING.txt" <<'TEXT'
How to put your version of pthread-embedded in this program

The steps are at the start of THIRD-PARTY-NOTICES.txt, in the folder above this one. Follow steps 1 to 3
there. Then do this in place of step 4:

4. In the engine's source, install the Rust toolchain that CONTRIBUTING.md names for the Vita. In the
   program's source, delete crates/retro-mugen-vita/target if it exists, and run
   scripts/package-vita-app.sh <the engine's source> retro-mugen-vita.vpk

The last line it prints names the file it made.
TEXT
# A reader of THIRD-PARTY-NOTICES.txt meets that step first, so its packaged copy starts by naming the other.
notices="THIRD-PARTY-NOTICES.txt"
{
  printf 'For this program, licences/REBUILDING.txt replaces step 4 below.\n\n'
  unzip -p "$app" "$notices"
} >"$licences/$notices"
(cd "$licences" && zip --quiet --recurse-paths "$app" licences "$notices")
echo "package-vita-app: $app"
