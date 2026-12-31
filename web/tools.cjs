// Checks the tools module (web/tools/) in headless Chromium, in its worker as a page uses it: the
// report on a made-up saved zoo, the errors, and a file changed byte by byte. No game files.
// usage: node web/tools.cjs <built web dir> [save.zoo]   (with a save it prints its report instead)
// Needs playwright-core and its Chromium (docs/web.md).
const assert = require('assert');
const fs = require('fs');
const http = require('http');
const path = require('path');
const { chromium } = require('playwright-core');

const TYPES = { '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' };
const [dir, save] = process.argv.slice(2);
if (!dir) {
  console.error('usage: node web/tools.cjs <built web dir> [save.zoo]');
  process.exit(2);
}

// A saved zoo of 2 x 2 tiles in the oldest version, the shortest one: one exhibit and nothing else.
function madeUp() {
  const parts = [];
  const u32 = (...ns) => ns.forEach((n) => parts.push(Buffer.from(Uint32Array.of(n).buffer)));
  const f32 = (n) => parts.push(Buffer.from(Float32Array.of(n).buffer));
  const zeros = (n) => parts.push(Buffer.alloc(n));
  parts.push(Buffer.from('TZFB'));
  u32(38, 2, 2, 0, 0); // the version, the size, the entrance
  const name = Buffer.from('Café "1"', 'latin1');
  u32(1, 1, 1, name.length); // one exhibit: its first tile, its name
  parts.push(name);
  u32(-1, -1, -1); // no gate
  [12.5, 3, 100, 4, 5, 60].forEach(f32); // donations and upkeep: this month, the last one, in all
  zeros(12 + 16);
  u32(1); // the id counter
  zeros(4 * 10); // the tiles
  u32(0); // no entity
  zeros(20 + 4 + 4); // the view, no scenario, no name counter
  zeros(4 + 12 + 1);
  u32(62); // the rating
  zeros(12 + 4);
  u32(1, 0, 0, 0); // the accounts: month and year, no table
  parts.push(Buffer.from(Uint16Array.of(2003, 3, 5, 14, 6, 30, 15, 250).buffer)); // the date
  f32(1234.5); // the cash
  zeros(4 + 8); // no thought, the clock
  return Buffer.concat(parts);
}

(async () => {
  // Any file is served under a folder, as the site does.
  const server = http.createServer((req, res) => {
    const file = path.join(dir, path.normalize(new URL(req.url, 'http://x').pathname).replace(/^\/sub/, ''));
    if (req.url == '/') return res.setHeader('Content-Type', 'text/html').end('<!doctype html>');
    fs.readFile(file, (e, data) => {
      res.statusCode = e ? 404 : 200;
      res.setHeader('Content-Type', TYPES[path.extname(file)] ?? 'application/octet-stream');
      res.end(data);
    });
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.evaluate(() => {
      const worker = new Worker('/sub/tools/worker.js');
      window.report = (blob) => new Promise((done, fail) => {
        worker.onmessage = (e) => done(e.data);
        worker.onerror = (e) => fail(new Error(e.message));
        worker.postMessage(blob);
      });
    });
    const text = (bytes) => page.evaluate((b64) => report(new Blob([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))])), bytes.toString('base64'));
    if (save) return console.log(await text(fs.readFileSync(save)));

    const good = madeUp();
    const r = JSON.parse(await text(good));
    const { format } = JSON.parse(fs.readFileSync(path.join(dir, 'tools', 'format.json')));
    assert.deepStrictEqual([r.format, r.ok], [format, true]);
    assert.deepStrictEqual(r.zoo.date, { year: 3, month: 3, day: 14 });
    assert.deepStrictEqual([r.zoo.cash, r.zoo.rating, r.zoo.width, r.zoo.exhibits], [1234, 62, 2, 1]);
    const [exhibit] = r.exhibits;
    assert.deepStrictEqual([exhibit.name, exhibit.month, exhibit.total], ['Café "1"', { donations: 12, upkeep: 4 }, { donations: 100, upkeep: 60 }]);
    console.log('ok: the report on a made-up zoo');

    const error = async (bytes) => JSON.parse(await text(bytes)).error;
    assert.strictEqual(await error(Buffer.alloc(0)), 'not-a-save');
    assert.strictEqual(await error(Buffer.from('PK a zip')), 'not-a-save');
    assert.strictEqual(await error(Buffer.from('TZFB\x01\0\0\0')), 'too-old');
    assert.strictEqual(await error(Buffer.from('TZFB\xff\0\0\0', 'latin1')), 'too-new');
    assert.strictEqual(await error(good.subarray(0, 60)), 'damaged');
    // The page makes the big files: one as big as the engine reads and one far over it.
    const big = (size) => page.evaluate(([b64, size]) => {
      const start = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      return report(new Blob([start, new Uint8Array(size - start.length)]));
    }, [good.toString('base64'), size]);
    assert.strictEqual(JSON.parse(await big(32 << 20)).ok, true);
    assert.strictEqual(JSON.parse(await big(300 << 20)).error, 'too-big');
    console.log('ok: the errors');

    let refused = 0;
    for (let at = 0; at < good.length; at++) {
      for (const value of [0x7f, 0xff]) {
        const bad = Buffer.from(good);
        bad[at] = value;
        refused += !JSON.parse(await text(bad)).ok;
      }
    }
    assert(refused > 0 && JSON.parse(await text(good)).ok);
    console.log(`ok: ${2 * good.length} damaged files, ${refused} refused, and the module still answers`);
  } finally {
    await browser.close();
    server.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
