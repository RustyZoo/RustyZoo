// The tools module with game files in a worker (docs/web.md): post it
//   { save, game }  where `save` is a saved zoo (a File, a Blob or an ArrayBuffer) and `game` is
//     'stored'                    the copy of the game files that the player keeps, read only, or
//     [{ path, file }, ...]       a picked folder: each File with its path below the folder, read in
//                                 place, copied nowhere;
// it posts back `{ report }`, the JSON text of `zoo::report_with_game`, or `{ error }`, one of
//   'no-game-files'   no stored copy, or no zoo.ini or zoodemo.ini in the folder
//   'not-recognised'  the files are not a game's (they do not open, hold no .ai file, or their types cannot be read)
//   'stopped'         the module failed (it did not load, a panic, no memory): this worker answers
//                     'stopped' to every later message too, start a new one
// Each message is answered once, in order.
let tools;
try {
  importScripts('../files.js', 'rustyzoo_tools_game.js');
  tools = RustyzooToolsGame();
} catch {
  tools = Promise.reject(new Error('the module did not load'));
}
tools.catch(() => {}); // answered by the first message

// The files of a picked folder for `lazyFs`, read in place: the folder that holds the shortest
// zoo.ini or zoodemo.ini is the root; none when there is no such folder.
function folderList(list) {
  const ini = list.filter((f) => /(^|\/)zoo(demo)?\.ini$/i.test(f.path)).sort((a, b) => a.path.length - b.path.length)[0];
  if (!ini) return null;
  const top = ini.path.slice(0, ini.path.lastIndexOf('/') + 1);
  const reader = new FileReaderSync();
  return list.filter((f) => f.path.startsWith(top)).map(({ path, file }) => ({
    path: path.slice(top.length), size: file.size,
    read: (a, b) => new Uint8Array(reader.readAsArrayBuffer(file.slice(a, b))),
  }));
}

// The game files of a message, or null.
async function gameFiles(game) {
  if (game === 'stored') return (await stored()) ? importedFiles().catch(() => null) : null;
  return Array.isArray(game) ? folderList(game) : null;
}

const answer = async ({ save, game }) => {
  const bytes = save instanceof Blob ? await save.arrayBuffer() : save;
  const files = await gameFiles(game);
  if (!files?.some((f) => /^zoo(demo)?\.ini$/i.test(f.path))) return { error: 'no-game-files' };
  const module = await tools;
  const { FS } = module;
  const fs = lazyFs(FS, files, (text) => console.warn(text));
  fs.endTrace(); // no record of the reads: nothing will prefetch them
  FS.mkdir('/zt');
  FS.mount(fs, {}, '/zt');
  try {
    const report = module.saveReportGame(new Uint8Array(bytes));
    // The game files that open but whose types cannot be read are not a game either.
    return report === null || JSON.parse(report).game?.error === 'game-files' ? { error: 'not-recognised' } : { report };
  } finally {
    FS.unmount('/zt');
    FS.rmdir('/zt');
  }
};

// One message at a time: the module and the files are used by one call only.
let turn = Promise.resolve();
let stopped = false;
onmessage = ({ data }) => {
  turn = turn
    .then(() => (stopped ? { error: 'stopped' } : answer(data)))
    .catch(() => ({ error: 'stopped' }))
    .then((out) => {
      stopped ||= out.error === 'stopped';
      postMessage(out);
    });
};
