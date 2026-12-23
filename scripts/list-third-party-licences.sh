#!/usr/bin/env sh
# Writes the "Rust crates" part of THIRD-PARTY-NOTICES.md: every crate from crates.io that the
# repository's programs use, grouped by licence, with each licence's text once.
#
# Usage: scripts/list-third-party-licences.sh
#
# The work is done by list-third-party-licences.py, which needs Cargo, Python 3 and the network
# (it fetches crates Cargo has not downloaded yet, and the licence texts). With Cargo and Python on
# this machine it runs here; otherwise, with Podman, it runs in the official Rust image, keeping
# Cargo's registry in CARGO_REGISTRY_CACHE (default ~/.cache/cargo-registry) between runs.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"

if command -v cargo >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
  exec python3 "$root/scripts/list-third-party-licences.py" "$root"
fi

command -v podman >/dev/null 2>&1 ||
  { echo "list-third-party-licences: needs Cargo and Python 3, or Podman" >&2; exit 1; }

registry="${CARGO_REGISTRY_CACHE:-$HOME/.cache/cargo-registry}"
mkdir -p "$registry"
exec nice podman run --rm \
  -e CARGO_BUILD_JOBS=2 \
  -v "$registry":/usr/local/cargo/registry:Z \
  -v "$root":/work:Z \
  -w /work \
  docker.io/library/rust:1-bookworm \
  python3 /work/scripts/list-third-party-licences.py /work
