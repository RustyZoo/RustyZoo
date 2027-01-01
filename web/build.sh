#!/bin/sh
# Builds the web version into a folder (default target/web): the page, files.js, audio.js, its logo, rustyzoo.js and
# rustyzoo.wasm; and in its folder tools/ the modules of the website's tools (web/tools/), with the format number.
# Needs Emscripten on the PATH (`source <emsdk>/emsdk_env.sh`) and
# `rustup target add wasm32-unknown-emscripten`. See docs/web.md.
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/web}
cargo build --profile web-release --target wasm32-unknown-emscripten --bin rustyzoo --bin rustyzoo_tools --bin rustyzoo_tools_game
built=target/wasm32-unknown-emscripten/web-release
# Binaryen's pass over a linked module, with the features the build uses (the stripped module does
# not say which): for speed the game, for size the tools.
optimise() {
  "$(dirname "$(command -v emcc)")/../bin/wasm-opt" "$1" --enable-bulk-memory --enable-exception-handling \
      --enable-mutable-globals --enable-nontrapping-float-to-int --enable-sign-ext "$2" -o "$3"
}
mkdir -p "$out/tools"
optimise -O3 "$built/rustyzoo.wasm" "$out/rustyzoo.wasm"
cp web/index.html web/files.js web/audio.js packaging/icon/png/rustyzoo-64.png "$built/rustyzoo.js" "$out/"
optimise -Oz "$built/rustyzoo_tools.wasm" "$out/tools/rustyzoo_tools.wasm"
optimise -Oz "$built/rustyzoo_tools_game.wasm" "$out/tools/rustyzoo_tools_game.wasm"
cp web/tools/worker.js web/tools/game_worker.js "$built/rustyzoo_tools.js" "$built/rustyzoo_tools_game.js" "$out/tools/"
# The format of the report, for a site that hides the tools of a format it does not know; "game" says
# that the tools with game files are there (the site only reads "format").
sed -n 's/^const FORMAT: u32 = \([0-9]*\);$/{"format": \1, "game": true}/p' src/zoo/report.rs > "$out/tools/format.json"
[ -s "$out/tools/format.json" ] || { echo "no report format in src/zoo/report.rs" >&2; exit 1; }
