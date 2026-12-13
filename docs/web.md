# Web build

An early build of RustyZoo that runs in a browser, on the player's own game files. Nothing is sent anywhere: the files are read in the page.

## Building

You need [Emscripten](https://emscripten.org/docs/getting_started/downloads.html) (emsdk) and the Rust target:

```sh
rustup target add wasm32-unknown-emscripten
source <emsdk>/emsdk_env.sh
web/build.sh            # writes target/web: index.html, rustyzoo.js, rustyzoo.wasm
python3 -m http.server -d target/web
```

Open the page, pick the game folder (the one with `zoo.ini` or `zoodemo.ini`): the game starts as `rustyzoo --data /zt run` does.

## How it works

- The same program as the native one, built with Emscripten. SDL3, built from source as elsewhere, draws in a WebGL canvas, plays through Web Audio and reads the mouse and keyboard.
- The window loop is unchanged: it blocks, and JSPI (`-sJSPI`, the link flags are in `.cargo/config.toml`) suspends it at each wait so the browser gets its turn. It needs a browser with JSPI (Chromium-based ones today).
- The files picked are copied into memory under `/zt`. The settings and saved games live in memory too, lost when the page closes.
- No network: crash reports, start statistics and updates fail as they do offline. No threads: the paint order runs on the main thread, on the 32 MB stack the link flags give.

## Smoke test

`node web/smoke.cjs <built folder> <game folder> <out.png> [seconds]` serves the folder, opens the page in headless Chromium, picks the game folder, waits (20 seconds by default) and saves the canvas; it prints the program's output and the share of the canvas that is not black. It needs `playwright-core` (found through `NODE_PATH`) and its Chromium, or another one named by `CHROME`. CI never runs it: it needs game files.
