#!/usr/bin/env bash
# The linker, and C compiler, of a libretro core for 32-bit ARM handhelds: zig, for a Cortex-A7
# with NEON and glibc 2.29, which an RK3126 handheld has. Rust's own name for the target,
# which zig doesn't know, is dropped. cargo-zigbuild does this for other targets, but refuses
# thumbv7neon-unknown-linux-gnueabihf.
set -euo pipefail

arguments=()
for argument in "$@"; do
  case "$argument" in
    --target=*) ;;
    *) arguments+=("$argument") ;;
  esac
done
exec zig cc -target arm-linux-gnueabihf.2.29 -mcpu=cortex_a7 "${arguments[@]}"
