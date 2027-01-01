#!/usr/bin/env bash
# Fails if a module of the website's tools (web/build.sh) is over its limit: what a visitor downloads,
# gzipped. The small one (`rustyzoo_tools`) keeps 300,000; the one with game files, which the site
# loads only when the visitor gives game files, has 750,000. A new tool may raise a limit, up to
# 1,500,000. Usage: ci/check-tools-size.sh [built web folder] (from the repository root)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
dir=${1:-target/web}/tools
status=0
# check <module> <worker script> <limit>
check() {
  local total=0 f packed
  for f in "$1.wasm" "$1.js" "$2"; do
    packed=$(gzip -9 -c "$dir/$f" | wc -c)
    total=$((total + packed))
    echo "$f: $(wc -c < "$dir/$f") bytes, $packed gzipped"
  done
  echo "$1 in all $total bytes gzipped, limit $3"
  [ "$total" -le "$3" ] || status=1
}
check rustyzoo_tools worker.js 300000
check rustyzoo_tools_game game_worker.js 750000
exit $status
