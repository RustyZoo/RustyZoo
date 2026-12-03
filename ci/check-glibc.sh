#!/bin/bash
# Fails if a Linux executable needs a glibc symbol newer than a limit (2.35, the Ubuntu 22.04
# baseline of the release builds, unless a second argument says otherwise).
# Usage: ci/check-glibc.sh <executable> [max version]
set -euo pipefail
bin=${1:?usage: ci/check-glibc.sh <executable> [max version]}
max=${2:-2.35}
newest=$(objdump -T "$bin" | grep -o 'GLIBC_[0-9.]*' | sed 's/^GLIBC_//' | sort -V | tail -n 1)
[ -n "$newest" ] || { echo "$bin: no glibc symbol found"; exit 1; }
if [ "$(printf '%s\n%s\n' "$newest" "$max" | sort -V | tail -n 1)" != "$max" ]; then
  echo "$bin needs GLIBC_$newest, newer than GLIBC_$max"
  exit 1
fi
echo "$bin needs at most GLIBC_$newest (limit GLIBC_$max)"
