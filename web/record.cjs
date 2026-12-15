// Checks the record of what a start reads (web/files.js, `keepStart`): each start keeps the blocks of
// the record before it, in order and once each, and ignores a record that does not fit the files.
// usage: node web/record.cjs
// Needs no build and no game files.
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const store = new Map();
const context = vm.createContext({ localStorage: { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) } });
vm.runInContext(fs.readFileSync(path.join(__dirname, 'files.js'), 'utf8'), context);

const BLOCK = 256 * 1024;
const files = [{ size: 10 * BLOCK }, { size: BLOCK + 1 }, { size: 0 }];
let failed = false;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  if (!ok) console.log(`  ${JSON.stringify(got)} instead of ${JSON.stringify(want)}`);
  failed ||= !ok;
};
const key = () => [...store.keys()][0];
const kept = () => JSON.parse(store.get(key()));
const reset = (old) => { store.clear(); if (old !== undefined) store.set(`rustyzoo.start.${files.length}.${files.reduce((n, f) => n + f.size, 0)}`, old); };

reset();
vm.runInContext('keepStart', context)(files, [[0, 0, 2], [1, 0, 1]]);
check('a first start is kept as it is', kept(), [[0, 0, 2], [1, 0, 1]]);

// A start that read less than the one before keeps what the first one read.
vm.runInContext('keepStart', context)(files, [[0, 0, 2]]);
check('a shorter start keeps the blocks of the record before it', kept(), [[0, 0, 2], [1, 0, 1]]);
vm.runInContext('keepStart', context)(files, [[0, 0, 2]]);
check('and keeps them again', kept(), [[0, 0, 2], [1, 0, 1]]);

reset(JSON.stringify([[0, 1, 3], [1, 0, 1]]));
vm.runInContext('keepStart', context)(files, [[0, 0, 2], [1, 0, 1]]);
check('the blocks of both are there once, a block joined to the run before it', kept(), [[0, 0, 2], [1, 0, 1], [0, 2, 2]]);

reset(JSON.stringify([[0, 8, 100], [5, 0, 1], [2, 0, 1], [0, -3, 2], [0, 'x', 1], null, 7]));
vm.runInContext('keepStart', context)(files, [[1, 0, 1]]);
check('a record that does not fit the files is dropped', kept(), [[1, 0, 1], [0, 8, 2]]);

reset('not json');
vm.runInContext('keepStart', context)(files, [[1, 0, 1]]);
check('a record that is not JSON is replaced', kept(), [[1, 0, 1]]);

reset();
vm.runInContext('keepStart', context)(files, []);
check('a start that read nothing keeps an empty record', kept(), []);

process.exitCode = failed ? 1 : 0;
