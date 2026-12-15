// What the engine asks of the page (src/window/web.rs), a library of the Emscripten link like
// web/report.js.

addToLibrary({
  // A number that changes when the files of /user/Saved Games changed under the list that the game
  // shows (web/index.html, `changed`).
  rustyzoo_saves_generation: () => Module.savesGeneration | 0,
  // The start-up is over: the game is about to play.
  rustyzoo_started: () => Module.onStarted?.(),
});
