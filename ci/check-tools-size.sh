#!/usr/bin/env bash
# Fails if the module of the website's tools (web/build.sh) is over its limit: what a visitor
# downloads, gzipped. A new tool may raise the limit, up to 1,500,000. Usage: ci/check-tools-size.sh [built web folder] (from the repository root)
set -eu
cd "$(git rev-parse --show-toplevel)"
dir=${1:-target/web}/tools
limit=300000
total=0
for f in rustyzoo_tools.wasm rustyzoo_tools.js worker.js; do
  packed=$(gzip -9 -c "$dir/$f" | wc -c)
  total=$((total + packed))
  echo "$f: $(wc -c < "$dir/$f") bytes, $packed gzipped"
done
echo "in all $total bytes gzipped, limit $limit"
[ "$total" -le "$limit" ]
