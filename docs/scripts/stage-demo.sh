#!/usr/bin/env sh
# Stages the browser demo into docs/public/demo/game/, where the demo page loads it:
# - the game's web page, crates/retro-mugen/web/index.html;
# - its package, crates/retro-mugen/web/pkg, which crates/retro-mugen/web/build.sh makes first;
# - a copy of a content folder (the one holding data/mugen.cfg), as the page's content/.
#
# Usage: docs/scripts/stage-demo.sh <content folder>
#
# RETRO_MUGEN_ONLINE_SERVICE, when set, names the online service in the copy's data/mugen.cfg,
# as an [Online] Service line; the content folder itself is never changed. Without it, the demo
# offers no online play, unless the content already names a service.
set -eu

die() {
  echo "stage-demo: $*" >&2
  exit 1
}

[ "$#" -eq 1 ] || die "usage: docs/scripts/stage-demo.sh <content folder>"
content="$(cd "$1" && pwd)" || die "no folder at $1"
[ -f "$content/data/mugen.cfg" ] || die "$content holds no data/mugen.cfg"

root="$(cd "$(dirname "$0")/../.." && pwd)"
web="$root/crates/retro-mugen/web"
[ -f "$web/pkg/retro_mugen.js" ] || die "no web package: run crates/retro-mugen/web/build.sh first"

staged="$root/docs/public/demo/game"
case "$content/" in
  "$staged"/*) die "the content folder can't be inside $staged, which is replaced" ;;
esac
rm -rf "$staged"
mkdir -p "$staged/content"
cp "$web/index.html" "$staged/index.html"
cp -R "$web/pkg" "$staged/pkg"
# Everything but the content's own repository and notes about it.
(cd "$content" && tar --exclude=./.git --exclude=./README.md -cf - .) | (cd "$staged/content" && tar -xf -)

service="${RETRO_MUGEN_ONLINE_SERVICE:-}"
if [ -n "$service" ]; then
  config="$staged/content/data/mugen.cfg"
  if grep -Eqi '^[[:space:]]*\[[[:space:]]*online[[:space:]]*\]' "$config"; then
    die "the content's mugen.cfg already has an [Online] section"
  fi
  case "$service" in
    wss://*) ;;
    *) die "RETRO_MUGEN_ONLINE_SERVICE must be a wss:// address" ;;
  esac
  # mugen.cfg is written with CRLF line ends, as M.U.G.E.N's own is.
  printf '\r\n[Online]\r\nService = %s\r\n' "$service" >>"$config"
  echo "stage-demo: the demo names an online service"
else
  echo "stage-demo: no RETRO_MUGEN_ONLINE_SERVICE; the demo offers no online play"
fi

echo "stage-demo: staged into docs/public/demo/game ($(du -sh "$staged" | cut -f1))"
