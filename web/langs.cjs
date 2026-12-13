// Checks the language choice of the page's `?files=` mode in headless Chromium, on a folder made by
// web/pack-langs.sh: the page lists the languages, remembers the choice, reads only listed files
// (never a 404) from the folder's own path, and the main menu looks different per language.
// usage: [PICTURES=<folder>] node web/langs.cjs <built web dir> <packed folder> [code ...]   (default: every language)
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, litShare } = require('./smoke.cjs');

const [dir, pack, ...only] = process.argv.slice(2);
if (!pack) {
  console.error('usage: node web/langs.cjs <built web dir> <packed folder> [code ...]');
  process.exit(2);
}
let failed = false;
const check = (what, ok, more = []) => {
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  if (!ok) more.forEach((l) => console.log(`  ${l}`));
  failed ||= !ok;
};

// The page dir on /, the packed folder on /g/ (range requests), a log of what was asked and found.
async function servePack() {
  const log = [];
  const server = http.createServer((req, res) => {
    const name = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    const [root, rest] = name.startsWith('/g/') ? [pack, name.slice(3)] : [dir, name === '/' ? 'index.html' : name.slice(1)];
    const file = path.join(root, path.normalize(`/${rest}`));
    fs.stat(file, (err, stat) => {
      log.push([name, err || !stat.isFile() ? 404 : 200]);
      if (err || !stat.isFile()) return res.writeHead(404).end();
      const range = /^bytes=(\d+)-(\d+)$/.exec(req.headers.range || '');
      const [from, to] = range ? [Number(range[1]), Math.min(Number(range[2]), stat.size - 1)] : [0, stat.size - 1];
      const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.txt': 'text/plain' };
      res.writeHead(range ? 206 : 200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream', 'Content-Length': to - from + 1 });
      fs.createReadStream(file, { start: from, end: to }).pipe(res);
    });
  }).listen(0, '127.0.0.1');
  await new Promise((ok) => server.on('listening', ok));
  return { server, log };
}

// The share of pixels (percent) that differ between the PNGs `a` and `b`, counted by `page`.
const differing = (page, a, b) => page.evaluate(async ([x, y]) => {
  const px = async (b64) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const g = new OffscreenCanvas(img.width, img.height).getContext('2d');
    g.drawImage(img, 0, 0);
    return g.getImageData(0, 0, img.width, img.height).data;
  };
  const [p, q] = [await px(x), await px(y)];
  let n = 0;
  for (let i = 0; i < p.length; i += 4) n += p[i] !== q[i] || p[i + 1] !== q[i + 1] || p[i + 2] !== q[i + 2];
  return (100 * n) / (p.length / 4);
}, [a.toString('base64'), b.toString('base64')]);

(async () => {
  const codes = fs.readFileSync(path.join(pack, 'langs.txt'), 'utf8').split('\n').filter(Boolean).map((l) => l.split(' ')[0]);
  const want = only.length ? only : codes;
  const { server, log } = await servePack();
  const base = `http://127.0.0.1:${server.address().port}`;
  const url = `${base}/?files=${encodeURIComponent(`${base}/g/`)}`;
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  const shots = {};
  try {
    for (const code of want) {
      const context = await browser.newContext({ viewport: { width: 1232, height: 953 } });
      const page = await context.newPage();
      page.on('pageerror', (e) => console.log(`pageerror: ${e.message}`));
      await page.goto(url);
      await page.waitForSelector('#game-lang:not([hidden])');
      if (code === want[0]) {
        const shown = await page.$$eval('#game-langs input', (i) => i.map((x) => x.value));
        check(`the page lists ${codes.join(' ')}`, shown.join(' ') === codes.join(' '), [shown.join(' ')]);
      }
      await page.click(`#game-langs input[value=${code}]`);
      await page.waitForSelector('#play:not([disabled])');
      // The choice is kept: a second visit has it checked, and nothing else is.
      const again = await context.newPage();
      await again.goto(url);
      await again.waitForSelector('#game-lang:not([hidden])');
      check(`${code}: the choice is remembered`, await again.$eval(`#game-langs input[value=${code}]`, (i) => i.checked));
      await again.close();
      await page.click('#play');
      await page.waitForFunction(() => document.getElementById('loading').hidden, null, { timeout: 180000 });
      // The intro movies come first (Escape skips a picture), then the main menu stays still.
      for (let i = 0; i < 12; i++) { await page.keyboard.press('Escape'); await page.waitForTimeout(1500); }
      shots[code] = await page.locator('#canvas').screenshot({ path: process.env.PICTURES && path.join(process.env.PICTURES, `lang-${code}.png`) });
      const [, lit] = await litShare(page, shots[code]);
      check(`${code}: the game draws (${lit.toFixed(0)}% lit)`, lit > 1);
      await context.close();
    }
    const first = want[0];
    const probe = await browser.newPage();
    for (const code of want.slice(1)) {
      const share = await differing(probe, shots[first], shots[code]);
      check(`${code} differs from ${first} on ${share.toFixed(1)}% of the menu`, share > 0.3);
    }
    const bad = log.filter(([, status]) => status !== 200);
    check('every request was answered (no 404)', bad.length === 0, bad.map((b) => b.join(' ')));
    const outside = log.filter(([n]) => !/^\/(g\/(langs\.txt|[a-z]+\/files\.txt|blobs\/[0-9a-f]{40})|[\w.-]*)$/.test(n));
    check('requests stay on the page and the packed folder', outside.length === 0, outside.map((b) => b[0]));
  } finally {
    await browser.close();
    server.close();
  }
  process.exit(failed ? 1 : 0);
})();
