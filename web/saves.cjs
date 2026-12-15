// Checks the saved games in headless Chromium, the folder picker answered with a folder of the
// page's own storage (OPFS `saves-test`): a game saved in play reaches the folder (the engine's run is
// headless here, so the page answers once it ends), and never IndexedDB; a new browser on the same
// profile lists it in Load Game and loads it; saved games left in IndexedDB by an older page are written into the folder once;
// without the folder API a save is downloaded and Load Game asks for the files, which the open list shows as they come; forgetting the
// a folder that refuses a save gets a message in the bar and the file's download offered there, the save written once a folder takes it, and a warning when the page closes while one is kept; forgetting the
// settings forgets the folder. With a pictures folder it saves the bottom bar and the game in its
// frame at two sizes, in English and French.
// usage: node web/saves.cjs <built web dir> <game folder> [pictures folder]
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, pick } = require('./smoke.cjs');

const [dir, game, pictures] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/saves.cjs <built web dir> <game folder> [pictures folder]');
  process.exit(2);
}
const SAVED = '/user/Saved Games';
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'rustyzoo-saves-'));
const kept = path.join(scratch, 'web.zoo');
const run = '--headless --passes 120 --clock 20';
let failed = false;
const check = (what, ok, more = []) => {
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  if (!ok) [].concat(more).forEach((l) => console.log(`  ${l}`));
  failed ||= !ok;
};

// The picker of folders gives `saves-test` of OPFS; `none` removes the API.
const folderPicker = () => {
  window.showDirectoryPicker = async () => (await navigator.storage.getDirectory()).getDirectoryHandle('saves-test', { create: true });
};
// A folder that lists and reads but refuses to create a file (a read-only folder), until `window.refusing` is false.
const refusingPicker = () => {
  window.showDirectoryPicker = async () => {
    const dir = await (await navigator.storage.getDirectory()).getDirectoryHandle('saves-test', { create: true });
    return {
      name: dir.name, kind: 'directory', entries: () => dir.entries(),
      queryPermission: async () => 'granted', requestPermission: async () => 'granted',
      getFileHandle: async (n, o) => { if (o?.create && window.refusing !== false) throw new DOMException('read-only folder', 'NotAllowedError'); return dir.getFileHandle(n); },
    };
  };
};
const noPicker = () => Object.defineProperty(window, 'showDirectoryPicker', { value: undefined });

// One browser on `profile` with `init` in its pages, at `query`: `body(page, lines)` runs in it.
async function visit(server, profile, init, query, body, viewport = { width: 1232, height: 953 }) {
  const context = await chromium.launchPersistentContext(profile, { executablePath: process.env.CHROME, viewport, locale: 'en-US', acceptDownloads: true });
  try {
    await context.addInitScript(init);
    const page = await context.newPage();
    const lines = [];
    page.on('console', (m) => lines.push(m.text()));
    page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
    await page.goto(`http://127.0.0.1:${server.address().port}/${query}`);
    return await body(page, lines);
  } finally {
    await context.close();
  }
}
const game$ = (args, script = '') => `?args=${encodeURIComponent(args)}&script=${encodeURIComponent(script)}`;

// Waits up to two minutes for a line of the page that matches `re`.
async function waitFor(page, lines, re) {
  const deadline = Date.now() + 120000;
  while (!lines.some((l) => re.test(l)) && Date.now() < deadline) await page.waitForTimeout(200);
}
const has = (lines, re) => lines.some((l) => re.test(l));
const at = (lines, re) => lines.findIndex((l) => re.test(l));
// The file `name` of the test folder: its bytes as base64, or null.
const inFolder = (page, name) => page.evaluate(async (n) => {
  try {
    const dir = await (await navigator.storage.getDirectory()).getDirectoryHandle('saves-test');
    const bytes = new Uint8Array(await (await (await dir.getFileHandle(n)).getFile()).arrayBuffer());
    return btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(''));
  } catch {
    return null;
  }
}, name);
// The keys of the user folder's IndexedDB under the saved games.
const idbSaves = (page) => page.evaluate((saved) => new Promise((ok) => {
  const open = indexedDB.open('/user');
  open.onsuccess = () => {
    const keys = open.result.transaction('FILE_DATA').objectStore('FILE_DATA').getAllKeys(IDBKeyRange.bound(`${saved}/`, `${saved}/\uffff`));
    keys.onsuccess = () => { ok(keys.result); open.result.close(); };
  };
}), SAVED);
const shot = (locator, name) => pictures && locator.screenshot({ path: path.join(pictures, name) });

(async () => {
  const server = await serve(dir);
  const profile = fs.mkdtempSync(path.join(scratch, 'profile-'));
  try {
    // A: the first start plays the tutorial; the folder is chosen in the bar; the script saves.
    await visit(server, profile, folderPicker, game$(run, `40 save ${SAVED}/web.zoo\n`), async (page, lines) => {
      await pick(page, game);
      await page.click('#folder-pick');
      await waitFor(page, lines, /pass 119 /);
      check('the folder is chosen', has(lines, /saves folder saves-test$/) && (await page.textContent('#folder-text')).includes('saves-test'), lines);
      await waitFor(page, lines, /web\.zoo written to the saves folder$/);
      check('the save is written to the folder', at(lines, /web\.zoo written to the saves folder$/) >= 0, lines);
      const bytes = await inFolder(page, 'web.zoo');
      check('the save is in the folder', bytes && bytes.length > 1000, [String(bytes?.length)]);
      if (bytes) fs.writeFileSync(kept, Buffer.from(bytes, 'base64'));
      check('the save is not in IndexedDB', (await idbSaves(page)).length === 0, await idbSaves(page));
    });
    // B: a new browser lists the save in Load Game (Ctrl+L in the menu) and loads it.
    await visit(server, profile, folderPicker, game$(run, `60 key l ctrl\n80 load ${SAVED}/web.zoo\n`), async (page, lines) => {
      await pick(page, game);
      await waitFor(page, lines, /pass 119 /);
      check('the settings are kept: no tutorial again', !has(lines, / menu game start scenario /), lines);
      check('the folder is kept', (await page.textContent('#folder-text')).includes('saves-test'), [await page.textContent('#saves')]);
      check('Load Game lists the save', has(lines, / menu game load list 1$/), lines);
      check('the save loads', has(lines, / menu game start load \/user\/Saved Games\/web\.zoo$/), lines);
      // A saved game as the older page kept it, in IDBFS.
      await page.evaluate(([saved, b64]) => new Promise((ok) => {
        const contents = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
        const open = indexedDB.open('/user');
        open.onsuccess = () => {
          const t = open.result.transaction('FILE_DATA', 'readwrite');
          t.objectStore('FILE_DATA').put({ timestamp: new Date(), mode: 0o100644, contents }, `${saved}/old.zoo`);
          t.oncomplete = () => { open.result.close(); ok(); };
        };
      }), [SAVED, fs.readFileSync(kept).toString('base64')]);
    });
    // C: the saved game of IndexedDB is offered, written into the folder and removed from there.
    await visit(server, profile, folderPicker, game$('--headless --passes 30 --clock 20'), async (page, lines) => {
      await pick(page, game);
      await page.waitForSelector('#migrate:not([hidden])', { timeout: 30000 }).catch(() => {});
      check('the old saved game is offered', await page.isVisible('#migrate'), [await page.textContent('#saves')]);
      await shot(page.locator('#bar'), 'bar-old-saves-en.png');
      await page.click('#migrate');
      await waitFor(page, lines, /saved games of this browser written/);
      const old = await inFolder(page, 'old.zoo');
      check('it is written into the folder', old && Buffer.from(old, 'base64').equals(fs.readFileSync(kept)), lines);
      check('it is removed from IndexedDB, once', (await idbSaves(page)).length === 0 && await page.isHidden('#migrate'), await idbSaves(page));
    });
    // D: without the API a save is downloaded (the engine's run ends first: the page answers after);
    // a new profile plays the tutorial, which has a game to save.
    await visit(server, fs.mkdtempSync(path.join(scratch, 'profile-')), noPicker, game$(run, `40 save ${SAVED}/down.zoo\n`), async (page, lines) => {
      const download = page.waitForEvent('download', { timeout: 120000 }).then(async (d) => { await d.saveAs(path.join(scratch, 'down.zoo')); return d.suggestedFilename(); }).catch(() => null);
      await pick(page, game);
      await waitFor(page, lines, /pass 119 /);
      check('the bar says that saves are downloaded', (await page.textContent('#folder-text')).includes('downloaded') && await page.isHidden('#folder-pick'), [await page.textContent('#saves')]);
      await waitFor(page, lines, /down\.zoo downloaded$/);
      const name = await download;
      const file = path.join(scratch, 'down.zoo');
      check('a save is downloaded', name === 'down.zoo' && fs.existsSync(file) && fs.statSync(file).size > 1000, lines);
      await shot(page.locator('#bar'), 'bar-download-en.png');
    });
    // D1: a folder that refuses the write: the bar says so, nothing is downloaded by itself, and the
    // download is offered in the bar, where a click gets the file.
    await visit(server, fs.mkdtempSync(path.join(scratch, 'profile-')), refusingPicker, game$(run, `40 save ${SAVED}/refused.zoo\n`), async (page, lines) => {
      let early = false;
      page.on('download', () => { early = true; });
      await pick(page, game);
      await page.click('#folder-pick');
      await waitFor(page, lines, /refused\.zoo not written to the saves folder/);
      check('a refused write is warned of', has(lines, /refused\.zoo not written to the saves folder/), lines);
      await page.waitForSelector('#unsaved:not([hidden])', { timeout: 10000 }).catch(() => {});
      const note = await page.textContent('#unsaved');
      check('the bar says which save was not written', note.includes('refused.zoo') && await page.isVisible('#unsaved-download'), [note]);
      const gap = await page.evaluate(() => {
        const [d, t] = ['#unsaved .dot', '#unsaved-text'].map((q) => document.querySelector(q).getBoundingClientRect());
        return t.left - d.right;
      });
      check('the refused-save message has a gap after its dot', gap >= 6, [String(gap)]);
      const closing = () => page.evaluate(() => { const e = new Event('beforeunload', { cancelable: true }); dispatchEvent(e); return e.defaultPrevented; });
      check('closing the page is warned of while a save is kept', await closing());
      await shot(page.locator('#bar'), 'bar-refused-en.png');
      await page.waitForTimeout(1000);
      check('no download starts by itself', !early && !has(lines, /refused\.zoo downloaded$/), lines);
      const download = page.waitForEvent('download', { timeout: 10000 }).then(async (d) => { await d.saveAs(path.join(scratch, 'refused.zoo')); return d.suggestedFilename(); }).catch(() => null);
      await page.click('#unsaved-download');
      const file = path.join(scratch, 'refused.zoo');
      check('a click on the bar downloads the save', (await download) === 'refused.zoo' && fs.existsSync(file) && fs.statSync(file).size > 1000, lines);
      check('the message goes once downloaded', await page.isHidden('#unsaved'), [await page.textContent('#saves')]);
    });
    // D1b: the folder takes writes again (Change gives it): the kept save is written, the message
    // goes, and closing the page is no longer warned of.
    await visit(server, fs.mkdtempSync(path.join(scratch, 'profile-')), refusingPicker, game$(run, `40 save ${SAVED}/later.zoo\n`), async (page, lines) => {
      await pick(page, game);
      await page.click('#folder-pick');
      await waitFor(page, lines, /later\.zoo not written to the saves folder/);
      await page.waitForSelector('#unsaved:not([hidden])', { timeout: 10000 }).catch(() => {});
      await page.evaluate(() => { window.refusing = false; });
      await page.click('#folder-pick');
      await page.waitForSelector('#unsaved', { state: 'hidden', timeout: 10000 }).catch(() => {});
      const bytes = await inFolder(page, 'later.zoo');
      check('a kept save is written once the folder is allowed', bytes && bytes.length > 1000 && await page.isHidden('#unsaved'), lines);
      check('closing the page is not warned of once nothing is kept', !(await page.evaluate(() => { const e = new Event('beforeunload', { cancelable: true }); dispatchEvent(e); return e.defaultPrevented; })));
    });
    // D2: without the API, Load Game in the menu of a window asks for files, and the list that is
    // open shows them as they come, with no second opening.
    await visit(server, profile, noPicker, '', async (page, lines) => {
      const chooser = page.waitForEvent('filechooser', { timeout: 120000 }).then((c) => c.setFiles(kept)).catch((e) => lines.push(`no file chooser: ${e.message}`));
      await pick(page, game);
      await page.waitForSelector('#loading', { state: 'hidden', timeout: 120000 });
      await page.waitForTimeout(1000);
      if (await page.evaluate(() => !!document.fullscreenElement)) await page.keyboard.press('Alt+Enter');
      await page.waitForFunction(() => !document.fullscreenElement);
      await page.waitForTimeout(1000);
      // The button of the main menu that lists the saved games (399,370 of the 800x600 menu), scaled.
      const box = await page.locator('#canvas').boundingBox();
      await page.mouse.click(box.x + (box.width * 399) / 800, box.y + (box.height * 370) / 600);
      await chooser;
      await waitFor(page, lines, /saved games list refreshed 1$/);
      check('Load Game asks for the file', has(lines, /1 saved games picked$/), lines.slice(-8));
      check('the open list shows the picked save at once', has(lines, /saved games list refreshed 1$/), lines.slice(-8));
    });
    // E: forgetting the settings forgets the folder: the tutorial again, no folder.
    await visit(server, profile, folderPicker, '?setup', async (page, lines) => {
      await page.waitForSelector('#forget');
      await page.click('#forget');
      await waitFor(page, lines, /settings forgotten$/);
      await page.goto(page.url().replace('?setup', game$('--headless --passes 30 --clock 20')));
      await pick(page, game);
      await waitFor(page, lines, /pass 29 /);
      check('forget forgets the settings', has(lines, /settings forgotten$/) && has(lines, / menu game start scenario /), lines);
      check('forget forgets the folder', (await page.textContent('#folder-text')).includes('none'), [await page.textContent('#saves')]);
    });
    // The pictures: the bar and the game filling its frame, in a window.
    if (pictures) {
      for (const lang of ['en', 'fr']) {
        await visit(server, profile, `localStorage.setItem('rustyzoo.lang', '${lang}'); (${folderPicker})()`, '', async (page, lines) => {
          await pick(page, game);
          await page.waitForSelector('#loading', { state: 'hidden', timeout: 120000 });
          await page.waitForTimeout(1000);
          if (await page.evaluate(() => !!document.fullscreenElement)) await page.keyboard.press('Alt+Enter');
          await page.waitForFunction(() => !document.fullscreenElement);
          await page.click('#folder-pick');
          for (const [width, height] of [[1232, 953], [1920, 1080]]) {
            await page.setViewportSize({ width, height });
            await page.waitForTimeout(1500);
            const fill = await page.evaluate(() => {
              const [c, s] = [document.getElementById('canvas'), document.getElementById('stage')];
              const r = c.getBoundingClientRect();
              return { css: [Math.round(r.width), Math.round(r.height)], room: [s.clientWidth - 8, s.clientHeight - 8], size: [c.width, c.height], rendering: c.style.imageRendering };
            });
            const fills = (fill.css[0] >= fill.room[0] - 1 || fill.css[1] >= fill.room[1] - 1) && fill.css[0] > fill.size[0];
            check(`${lang} ${width}x${height}: the game fills its frame, ratio kept`, fills && Math.abs(fill.css[0] / fill.css[1] - fill.size[0] / fill.size[1]) < 0.01, [JSON.stringify(fill)]);
            await shot(page, `framed-${lang}-${width}x${height}.png`);
          }
          await shot(page.locator('#bar'), `bar-${lang}.png`);
          // A click on the main menu's load button (399,370 of the 800x600 menu), scaled: the list is read.
          const box = await page.locator('#canvas').boundingBox();
          await page.mouse.click(box.x + (box.width * 399) / 800, box.y + (box.height * 370) / 600);
          await waitFor(page, lines, /saves folder read$/);
          check(`${lang}: a click on the scaled game lands where it is drawn`, has(lines, /saves folder read$/), lines.slice(-5));
        });
      }
    }
  } finally {
    server.close();
    fs.rmSync(scratch, { recursive: true, force: true });
  }
  process.exitCode = failed ? 1 : 0;
})();
