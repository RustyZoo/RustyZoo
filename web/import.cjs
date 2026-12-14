// Checks the import of the game files and the reads on demand, in headless Chromium: a first visit
// imports the game folder and plays, a second on the same profile plays without importing (its
// canvas saved and lit), a third forgets the files and imports the zip, if given; then the page
// reads the folder over HTTP (`?files=`). Prints the time of each step, the bytes read and the
// memory used. With a folder for pictures, saves the launcher in English and French at desktop and
// phone widths.
// usage: node web/import.cjs <built web dir> <game folder> [zip of it] [pictures folder]
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, load, litShare } = require('./smoke.cjs');

const [dir, game, zip, pictures] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/import.cjs <built web dir> <game folder> [zip of it] [pictures folder]');
  process.exit(2);
}
const HEADLESS = encodeURIComponent('--headless --passes 60 --clock 20');
let failed = false;
const check = (what, ok, more = []) => {
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  if (!ok) more.forEach((l) => console.log(`  ${l}`));
  failed ||= !ok;
};
const seconds = (since) => ((Date.now() - since) / 1000).toFixed(1);

// One page of `context` at `query`: `steps(page, lines)` runs on it.
async function visit(context, base, query, steps) {
  const page = await context.newPage();
  const lines = [];
  page.on('console', (m) => lines.push(m.text()));
  page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
  await page.goto(`${base}/${query}`);
  try {
    return await steps(page, lines);
  } finally {
    await page.close();
  }
}

// Presses Play and waits for a line that matches `until` (ten minutes at most), or `until`
// milliseconds; prints the time taken, the bytes read, the cache and the memory.
async function play(page, lines, what, until) {
  const start = Date.now();
  await page.click('#play');
  const deadline = Date.now() + (typeof until === 'number' ? until : 600000);
  const done = () => typeof until !== 'number' && lines.some((l) => until.test(l));
  while (!done() && Date.now() < deadline) await page.waitForTimeout(250);
  const m = await page.evaluate(() => ({ ...files.stats, wasm: memory.buffer.byteLength, js: performance.memory.usedJSHeapSize }));
  const mb = (n) => `${(n / 1048576).toFixed(0)} MB`;
  console.log(`${what}: ${seconds(start)} s, ${mb(m.read)} read in ${m.misses} reads, cache ${mb(m.cached)}, wasm memory ${mb(m.wasm)}, JS heap ${mb(m.js)}`);
  check(`${what} plays`, typeof until === 'number' || done(), lines.slice(-20));
  return m;
}

(async () => {
  const server = await serve(dir, game);
  const base = `http://127.0.0.1:${server.address().port}`;
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'rustyzoo-import-'));
  const options = { executablePath: process.env.CHROME, viewport: { width: 1024, height: 900 } };
  try {
    let context = await chromium.launchPersistentContext(profile, options);
    await visit(context, base, `?args=${HEADLESS}`, async (page, lines) => {
      const start = Date.now();
      await load(page, game);
      console.log(`import: ${seconds(start)} s, ${await page.textContent('#kept')}`);
      const names = await page.evaluate(async () => (await importedFiles()).map((f) => f.path));
      check('the import keeps the game files', names.some((n) => /^zoo(demo)?\.ini$/i.test(n)), names);
      check('the import leaves the rest', !names.some((n) => /\.(pdf|rtf|wmv)$|^dw\.exe$/i.test(n)), names);
      await play(page, lines, 'first start', /^pass 59 /);
    });
    await context.close();

    context = await chromium.launchPersistentContext(profile, options);
    await visit(context, base, '', async (page, lines) => {
      await page.waitForSelector('#play:not([disabled])');
      check('a new visit finds the files', await page.isVisible('#ready') && !(await page.isVisible('#drop')));
      for (const lang of pictures ? ['fr', 'en'] : []) {
        await page.click(`[data-lang=${lang}]`);
        await page.locator('#launcher').screenshot({ path: path.join(pictures, `launcher-ready-${lang}.png`) });
      }
      await play(page, lines, 'second start, after 30 s', 30000);
      const shot = await page.locator('#canvas').screenshot({ path: pictures && path.join(pictures, 'game.png') });
      const [size, lit] = await litShare(page, shot);
      check(`the game draws (${size}, ${lit.toFixed(0)}% lit)`, lit >= 1, lines.slice(-20));
    });
    if (zip) {
      await visit(context, base, `?args=${HEADLESS}`, async (page, lines) => {
        await page.waitForSelector('#play:not([disabled])');
        await page.click('#forget-files');
        await page.waitForSelector('#drop');
        check('forget my files removes them', !(await page.isVisible('#ready')));
        const start = Date.now();
        await load(page, zip);
        console.log(`zip import: ${seconds(start)} s, ${await page.textContent('#kept')}`);
        await play(page, lines, 'start from the zip', /^pass 59 /);
      });
    }
    await context.close();

    const browser = await chromium.launch({ executablePath: process.env.CHROME });
    context = await browser.newContext({ viewport: options.viewport });
    await visit(context, base, `?files=${encodeURIComponent(`${base}/game/`)}&args=${HEADLESS}`, async (page, lines) => {
      await page.waitForSelector('#play:not([disabled])');
      await play(page, lines, 'start over HTTP', /^pass 59 /);
    });
    if (pictures) {
      for (const [name, width, height] of [['desktop', 1280, 860], ['phone', 390, 844]]) {
        for (const lang of ['en', 'fr']) {
          await context.addInitScript((l) => localStorage.setItem('rustyzoo.lang', l), lang);
          const page = await context.newPage();
          await page.setViewportSize({ width, height });
          await page.goto(`${base}/`);
          await page.waitForSelector('#drop');
          await page.screenshot({ path: path.join(pictures, `launcher-${name}-${lang}.png`), fullPage: true });
          await page.close();
        }
      }
    }
    await browser.close();
  } finally {
    server.close();
    fs.rmSync(profile, { recursive: true, force: true });
  }
  process.exitCode = failed ? 1 : 0;
})();
