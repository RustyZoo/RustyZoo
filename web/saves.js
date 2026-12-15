// The saved games of the page, for the engine (src/window/web.rs): a number that changes when the
// files of /user/Saved Games changed under the list that the game shows (web/index.html, `changed`).
// A library of the Emscripten link, like web/report.js.

addToLibrary({
  rustyzoo_saves_generation: () => Module.savesGeneration | 0,
});
