#!/usr/bin/env sh
# Builds the web version into crates/retro-mugen/web/pkg.
# Needs the wasm32-unknown-unknown target and the wasm-bindgen CLI at the
# version in Cargo.lock.
#
# Serve crates/retro-mugen/web, with the M.U.G.E.N content folder (the one
# holding data/) at web/content, with a server that answers HTTP Range
# requests (see the README), for example:
#   ln -s /path/to/mugen crates/retro-mugen/web/content
#   python3 crates/retro-mugen/web/serve.py --port 3000
#
# Online play goes through the service mugen.cfg's [Online] Service names, or
# the one the page's `online` query parameter names, which wins:
#   http://localhost:3000/?online=wss://online.example.org
set -eu
root="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$root"
# `netplay`: the page carries online play's transport. `web`: the workspace's profile for this
# build (the root Cargo.toml), the release profile with link-time optimisation.
cargo build -p retro-mugen --lib --target wasm32-unknown-unknown --profile web --features netplay
wasm-bindgen --target web --out-dir crates/retro-mugen/web/pkg --out-name retro_mugen \
  target/wasm32-unknown-unknown/web/retro_mugen.wasm
# The Japanese face, fetched from app://fonts/ only when a screen's text needs it
# (crates/retro-mugen-engine-host/fonts/README.md).
mkdir -p crates/retro-mugen/web/pkg/fonts
cp crates/retro-mugen-engine-host/fonts/BIZUDGothic-Regular-*.ttf crates/retro-mugen/web/pkg/fonts/
