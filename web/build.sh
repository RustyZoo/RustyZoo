#!/bin/sh
# Builds the web version into a folder (default target/web): the page, files.js, audio.js, its logo, rustyzoo.js and
# rustyzoo.wasm.
# Needs Emscripten on the PATH (`source <emsdk>/emsdk_env.sh`) and
# `rustup target add wasm32-unknown-emscripten`. See docs/web.md.
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/web}
cargo build --profile web-release --target wasm32-unknown-emscripten --bin rustyzoo
built=target/wasm32-unknown-emscripten/web-release
# Binaryen's speed pass over the linked module, with the features the build uses (the stripped module
# does not say which).
opt="$(dirname "$(command -v emcc)")/../bin/wasm-opt"
"$opt" -O3 --enable-bulk-memory --enable-exception-handling --enable-mutable-globals \
    --enable-nontrapping-float-to-int --enable-sign-ext "$built/rustyzoo.wasm" -o "$built/rustyzoo.opt.wasm"
mkdir -p "$out"
cp "$built/rustyzoo.opt.wasm" "$out/rustyzoo.wasm"
cp web/index.html web/files.js web/audio.js packaging/icon/png/rustyzoo-64.png "$built/rustyzoo.js" "$out/"
