// Adds the calls of the tools module (src/bin/rustyzoo_tools.rs) to its object, for the link
// (`--post-js`, build.rs): `RustyzooTools()` gives a promise of the object, in a page or a worker.

// The report on a saved zoo: the bytes of the file (a Uint8Array) in, the JSON text out. A file over
// the 32 MiB the engine reads is refused by its first bytes, so a huge one is not copied whole.
Module['saveReport'] = (bytes) => {
  bytes = bytes.subarray(0, (32 << 20) + 1);
  const at = _malloc(bytes.length);
  try {
    HEAPU8.set(bytes, at);
    return UTF8ToString(_rustyzoo_save_report(at, bytes.length));
  } finally {
    _free(at);
  }
};
