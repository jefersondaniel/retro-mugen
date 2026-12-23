#!/usr/bin/env bash
# Fails when a Linux program or library needs a newer glibc than the systems it is for.
#
# Usage: scripts/check-glibc-version.sh <newest glibc allowed, such as 2.29> <file> ...
set -euo pipefail

[ "$#" -ge 2 ] || { echo "usage: scripts/check-glibc-version.sh <version> <file> ..." >&2; exit 1; }
allowed="$1"
shift
for file in "$@"; do
  needed="$(readelf --version-info "$file" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
  [ -n "$needed" ] || { echo "check-glibc-version: $file names no glibc version" >&2; exit 1; }
  if [ "$(printf '%s\n%s\n' "$allowed" "$needed" | sort -V | tail -n 1)" != "$allowed" ]; then
    echo "check-glibc-version: $file needs glibc $needed, newer than $allowed" >&2
    exit 1
  fi
  echo "check-glibc-version: $file needs glibc $needed (at most $allowed)"
done
