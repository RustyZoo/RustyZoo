#!/bin/sh
# Builds the web version into a folder (default target/web): the page, files.js, report.js, its logo,
# rustyzoo.js and rustyzoo.wasm. RUSTYZOO_CRASH_DSN in the environment turns the bug reports on (F8).
# Needs Emscripten on the PATH (`source <emsdk>/emsdk_env.sh`) and
# `rustup target add wasm32-unknown-emscripten`. See docs/web.md.
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/web}
cargo build --release --target wasm32-unknown-emscripten --bin rustyzoo
built=target/wasm32-unknown-emscripten/release
mkdir -p "$out"
cp web/index.html web/files.js web/report.js packaging/icon/png/rustyzoo-64.png "$built/rustyzoo.js" "$built/rustyzoo.wasm" "$out/"
