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

Open the page, pick the game folder (the one with `zoo.ini` or `zoodemo.ini`): the game starts as `rustyzoo --data /zt run` does. `?args=` adds words after `run` (`?args=maps/default.zoo`), `?script=` a script (`--script`, see docs/usage.md).

Below the game, a saved game can be exported (downloaded as a `.zoo`) or imported. "Forget my settings and saved games", on the first screen, removes everything the page stored.

CI builds the web version (the job `web`, Emscripten pinned) but never runs it.

## How it works

- The same program as the native one, built with Emscripten. SDL3, built from source as elsewhere, draws in a WebGL canvas, plays through Web Audio and reads the mouse and keyboard.
- The window loop is unchanged: it blocks, and JSPI (`-sJSPI`, the link flags are in `.cargo/config.toml`) suspends it at each wait so the browser gets its turn. It needs a browser with JSPI (Chromium-based ones today).
- The files picked are copied into memory under `/zt`. The user folder (`RUSTYZOO_USER_DIR=/user`: settings, saved games, snapshots) is IDBFS: read from the browser's IndexedDB before the game starts, written back after each file written, renamed or removed there.
- No network: crash reports, start statistics and updates fail as they do offline. No threads: the paint order runs on the main thread, on the 32 MB stack the link flags give.

## Smoke tests

`node web/smoke.cjs <built folder> <game folder> <out.png> [seconds]` serves the folder, opens the page in headless Chromium, picks the game folder (a link to it is followed), waits (20 seconds by default) and saves the canvas; it prints the program's output and the share of the canvas that is not black, and fails when it is all black.

`node web/saves.cjs <built folder> <game folder>` checks that the user folder outlives the browser: a headless first start plays the tutorial (a setting says it did), which saves itself, the browser closes, a second one on the same profile lists the save, keeps the settings, loads and exports the save; a third forgets everything, then imports the exported save.

Both need `playwright-core` (found through `NODE_PATH`) and its Chromium, or another one named by `CHROME`. CI never runs them: they need game files.
