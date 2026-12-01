#!/usr/bin/env bash
# Extracts a trial installer with the engine's own cabinet reader and compares the file names and
# the SHA-256 of every file with the tree that ci/fetch-trials.sh extracted with 7-Zip.
# Usage: ci/check-cab.sh <installer.exe> <7-Zip tree> <scratch dir (created, removed)>
set -eu
[ $# = 3 ] || { echo "usage: $0 <installer.exe> <tree> <scratch>" >&2; exit 1; }
exe=$1 tree=$2 out=$3
rm -rf "$out"
cargo run --release -q --example extract_installer -- "$exe" "$out"
list() { (cd "$1" && find . -type f -exec sha256sum {} + | sort -k2); }
if diff <(list "$tree") <(list "$out"); then
  echo "$(basename "$exe"): $(find "$out" -type f | wc -l | tr -d ' ') files, names and sha256 equal to the 7-Zip tree"
else
  echo "$(basename "$exe"): differs from the 7-Zip tree" >&2
  exit 1
fi
rm -rf "$out"
