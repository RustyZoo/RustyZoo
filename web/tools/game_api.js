// Adds the call of the tools module with game files (src/bin/rustyzoo_tools_game.rs) to its object,
// for the link (`--post-js`, build.rs): `RustyzooToolsGame()` gives a promise of the object, in a worker.

// The report on a saved zoo with its `game` block: the bytes of the file (a Uint8Array) in, the JSON
// text out, read from the game files mounted at /zt; null when they do not open. A file over the
// 32 MiB the engine reads is refused by its first bytes, so a huge one is not copied whole.
Module['saveReportGame'] = (bytes) => {
  bytes = bytes.subarray(0, (32 << 20) + 1);
  const at = _malloc(bytes.length);
  try {
    HEAPU8.set(bytes, at);
    const text = _rustyzoo_save_report_game(at, bytes.length);
    return text ? UTF8ToString(text) : null;
  } finally {
    _free(at);
  }
};
