# Web build

An early build of RustyZoo that runs in a browser, on the player's own game files. Nothing is sent anywhere: the files are read in the page.

## Building

You need [Emscripten](https://emscripten.org/docs/getting_started/downloads.html) (emsdk) and the Rust target:

```sh
rustup target add wasm32-unknown-emscripten
source <emsdk>/emsdk_env.sh
web/build.sh            # writes target/web: index.html, files.js, the logo, rustyzoo.js, rustyzoo.wasm
python3 -m http.server -d target/web
```

Open the page, the launcher: drop the game folder (the one with `zoo.ini` or `zoodemo.ini`) or a zip of it on it, or choose either. The files the game reads (not the documents, the Windows Media videos, the DirectX setup, the saved games of the original, nor the programs and libraries other than the game's own: `install::needed`) are copied into the page's private storage (OPFS), with a progress bar; later visits find them ready, and "Forget my files" removes them. The launcher also has the native launcher's options: the game version (Original or Enhanced, passed as `--profile`), "Show this window at start" (when cleared, a visit with the files ready starts the game at once; `?setup` shows the launcher anyway), the language of the page (English or French), and links to the changelog and the privacy policy. A browser without JSPI or OPFS gets a message instead. Play starts the game as `rustyzoo --data /zt run` does. `?args=` adds words after `run` (`?args=maps/default.zoo`), `?script=` a script (`--script`, see docs/usage.md).

`?files=<url>` reads the game files from that HTTP folder instead of the imported ones, with range requests; `<url>/files.txt` lists them, one `<size> <path>` line each (`find . -type f -printf '%s %P\n'` in the folder writes it). Without it nothing is fetched but the page itself.

From Play until the game draws its first frame, a loading screen in the launcher's style (English or French) shows what the page is doing: a bar that follows the bytes the file system has read against what a start reads (measured: about 5 MB for the trials, 62 MB for the full game; a game that reads more gets a bar without a value), and the stage (downloading the game files over `?files=`, reading them, starting the game). It goes at the first WebGL draw call of the game, not on a timer. A game that stops before that, or aborts, leaves its message and a "Back to the launcher" link (`?setup`, keeping `?files=`). Reads and requests are the same with or without the screen.

The game page is the site's look: the paper background, a slim header with the logo and the name, the canvas in a wooden frame, and under it a bar with the changelog and privacy links, the way back to the launcher, the saves folder ("Saves folder: <name> · Change") and a Full screen button, which sends the game its own switch (Alt+Enter); in full screen only the game shows. A game starts in full screen when the ini says so (the trials do); Alt+Enter or Escape leaves it. The canvas fills the frame, its ratio kept, scaled by CSS once the game has drawn (SDL maps the mouse by the CSS size): crisp pixels at a whole scale, smooth otherwise. SDL also reads the CSS size when it makes its window and when full screen ends, to learn the size of its window; the scaled size is a class that the page takes off at those moments, so that the canvas is then as large as the game. "Forget my settings", on the launcher, removes the settings and the choice of the saves folder.

Saved games never live only in the browser. Where the browser has the File System Access API (Chromium), the player picks a saves folder on their disk once: with Choose in the bar, or at the first save or Load Game. The page keeps its handle in IndexedDB; on a later visit Play asks the browser for the permission again (one click), else the bar shows Allow. The game's own Save writes there and its Load Game lists that folder. Without the API, or without the permission, a save is downloaded as a `.zoo` and Load Game opens a file picker for `.zoo` files. Saved games that an older page kept in IndexedDB are offered once in the bar, written into the folder (or downloaded) and then removed from there.

CI builds the web version (the job `web`, Emscripten pinned) but never runs it.

## How it works

- The same program as the native one, built with Emscripten. SDL3, built from source as elsewhere, draws in a WebGL canvas, plays through Web Audio and reads the mouse and keyboard.
- The window loop is unchanged: it blocks, and JSPI (`-sJSPI`, the link flags are in `.cargo/config.toml`) suspends it at each wait so the browser gets its turn. It needs a browser with JSPI (Chromium-based ones today).
- The game files are mounted read-only at `/zt` (`web/files.js`): a read of the engine waits, suspended by JSPI, for the 256 KB blocks it needs, read from OPFS (or over HTTP) and kept in a 64 MB cache, the least recently used dropped first; the page wraps the engine's `fd_read` and `fd_pread` imports for that. The user folder (`RUSTYZOO_USER_DIR=/user`: settings, snapshots) is IDBFS: read from the browser's IndexedDB before the game starts, written back after each file written, renamed or removed there. Its `Saved Games` is a MEMFS mount that IDBFS leaves out: the mirror of the saves folder, filled before the game starts and each time the game opens it to list it. The engine saves by writing a file beside and renaming it there; the page wraps the `__syscall_renameat` import so that the file is written to the folder (or downloaded) before the engine hears that the rename is done, and a folder that refuses it makes the rename fail, so the game says the save failed. The `__syscall_openat` import is wrapped the same way to read the folder again, or ask for files, when the game lists it.
- No network: crash reports, start statistics and updates fail as they do offline. No threads: the paint order runs on the main thread, on the 32 MB stack the link flags give.

## Smoke tests

`node web/smoke.cjs <built folder> <game folder or zip> <out.png> [seconds]` serves the folder, opens the page in headless Chromium, imports the game folder or zip (a link to it is followed), presses Play, waits (20 seconds by default) and saves the canvas; it prints the program's output and the share of the canvas that is not black, and fails when it is all black.

`node web/saves.cjs <built folder> <game folder> [pictures folder]` checks the saved games, the folder picker answered with a folder of the page's storage: a headless first start saves a game, which reaches the folder before the game says it is saved, and never IndexedDB; a second browser on the same profile keeps the settings and the folder, lists the save in Load Game and loads it; a saved game left in IndexedDB is offered, written into the folder and removed; without the API, Load Game asks for the file and a save is downloaded; forgetting the settings forgets the folder. With a pictures folder it also checks that the game fills its frame at 1232x953 and 1920x1080 and that a click on the scaled menu lands on the button drawn there, and saves the bar and the framed game in English and French.

`node web/import.cjs <built folder> <game folder> [zip] [pictures folder]` checks the import: a first visit imports the folder (and leaves the documents out) and plays headless, a second on the same profile finds the files and plays in the canvas, a third forgets the files and imports the zip; then a page reads the folder over HTTP (`?files=`). It prints the time of each start, the bytes read, the cache and the memory; with a pictures folder it saves the launcher in both languages at desktop and phone widths and the game.

`node web/loading.cjs <built folder> <game folder> [pictures folder]` checks the loading screen and the game page: per language, with the game files imported and over HTTP (reads made slow so that the bar can be seen), the bar moves with the reads, reaches the end and the screen goes; the page fits the window without scrollbars at 1232x953, 1920x1080 and 1366x768, scales a larger game down, and goes to full screen and back; an engine that stops leaves the error and the link back. With a pictures folder it saves the screen half way, the page and the error.

`node web/early.cjs` needs no build and no game files: a stub engine checks that a stray error or rejection before the first frame leaves the loading screen alone and that it still hides at the first frame, that the engine's end or abort shows the stop, and that a failed read of the imported files at Play shows the message and leaves Play usable.

`node web/pointer.cjs <built folder> <game folder>` checks that the game sees the pointer where the cursor is: on the main menu it hovers around two entries, framed, in full screen and after the Full screen button, at two window sizes and at device pixel ratios 1 and 2, and fails when the entry lights up more than a few pixels from where it is drawn. It takes a few minutes.

All five need `playwright-core` (found through `NODE_PATH`) and its Chromium, or another one named by `CHROME`. CI never runs them: they need game files.
