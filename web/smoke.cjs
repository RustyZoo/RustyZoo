// Boots the web build in headless Chromium on a game folder or a zip of it, imported through the
// page, and saves what the page shows; fails when the canvas stays black, when the AudioContext is
// not running after the click, or when the AudioWorklet has played nothing but silence.
// usage: node web/smoke.cjs <built web dir> <game folder or zip> <out.png> [seconds]
// Needs `playwright-core` (NODE_PATH) and its Chromium, or another one named by $CHROME. Never run by CI: it needs game files.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium, firefox } = require('playwright-core');

const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };

// Serves the folder `dir` on a free local port, and the folder `game`, if any, under /game/ with
// range requests and its listing `files.txt` (for the page's `?files=`).
async function serve(dir, game) {
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://x');
    const name = decodeURIComponent(url.pathname);
    const [root, rest] = game && name.startsWith('/game/') ? [game, name.slice(6)] : [dir, name === '/' ? 'index.html' : name];
    const file = path.join(root, path.normalize(`/${rest}`));
    if (game && root === game && rest === 'files.txt') {
      res.end(list(game).map((f) => `${fs.statSync(path.join(game, f)).size} ${f}\n`).join(''));
      return;
    }
    fs.stat(file, (err, stat) => {
      if (err || !stat.isFile()) return res.writeHead(404).end();
      const range = /^bytes=(\d+)-(\d+)$/.exec(req.headers.range || '');
      const [from, to] = range ? [Number(range[1]), Math.min(Number(range[2]), stat.size - 1)] : [0, stat.size - 1];
      res.writeHead(range ? 206 : 200, {
        'Content-Type': types[path.extname(file)] || 'application/octet-stream',
        'Content-Length': to - from + 1,
      });
      fs.createReadStream(file, { start: from, end: to }).pipe(res);
    });
  }).listen(0, '127.0.0.1');
  await new Promise((ok) => server.on('listening', ok));
  return server;
}

// Every file below `dir` (links followed), by its path relative to it.
function list(dir, prefix = '') {
  return fs.readdirSync(path.join(dir, prefix), { withFileTypes: true }).flatMap((e) => {
    const rel = prefix + e.name;
    return fs.statSync(path.join(dir, rel)).isDirectory() ? list(dir, `${rel}/`) : [rel];
  });
}

// Imports the game folder or zip `game` through the page, unless the page has files ready, and
// waits until it can play (ten minutes at most).
async function load(page, game) {
  await page.waitForFunction(() => !document.getElementById('drop').hidden || !document.getElementById('ready').hidden);
  if (!(await page.isVisible('#ready'))) {
    // A link is followed: Chromium picks nothing in a link to a folder.
    const real = fs.realpathSync(game);
    await page.setInputFiles(real.endsWith('.zip') ? '#zip' : '#folder', real);
  }
  await page.waitForSelector('#play:not([disabled])', { timeout: 600000 });
}

// Imports if needed (see `load`), then presses Play.
async function pick(page, game) {
  await load(page, game);
  await page.click('#play');
}

// The size of the PNG `shot` and the share of its pixels that are not black, counted by `page`.
async function litShare(page, shot) {
  return page.evaluate(async (b64) => {
    const img = new Image();
    img.src = `data:image/png;base64,${b64}`;
    await img.decode();
    const c = new OffscreenCanvas(img.width, img.height);
    const g = c.getContext('2d');
    g.drawImage(img, 0, 0);
    const px = g.getImageData(0, 0, img.width, img.height).data;
    let n = 0;
    for (let i = 0; i < px.length; i += 4) n += px[i] + px[i + 1] + px[i + 2] > 0;
    return [`${img.width}x${img.height}`, 100 * n / (px.length / 4)];
  }, shot.toString('base64'));
}

module.exports = { serve, load, pick, litShare };

if (require.main === module) {
  const [dir, game, out, seconds = '20'] = process.argv.slice(2);
  if (!out) {
    console.error('usage: node web/smoke.cjs <built web dir> <game folder or zip> <out.png> [seconds]');
    process.exit(2);
  }
  (async () => {
    const server = await serve(dir);
    // BROWSER=firefox runs Firefox (headed: it needs a display, see docs/web.md).
    const browser = process.env.BROWSER == 'firefox' ? await firefox.launch({ headless: false }) : await chromium.launch({ executablePath: process.env.CHROME });
    try {
      const page = await browser.newPage({ viewport: { width: 1024, height: 900 } });
      const lines = [];
      page.on('console', (m) => lines.push(m.text()));
      page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
      await page.goto(`http://127.0.0.1:${server.address().port}/`);
      await pick(page, game);
      await page.waitForTimeout(Number(seconds) * 1000);
      const shot = await page.locator('#canvas').screenshot({ path: out });
      const [size, lit] = await litShare(page, shot);
      const [state, peak] = await page.evaluate(() => [window.rustyzooAudio?.context?.state, window.rustyzooAudio?.peak ?? 0]);
      for (const l of lines) console.log(l);
      console.log(`canvas ${size} ${lit.toFixed(1)}% lit`);
      console.log(`audio ${state}, loudest sample ${peak.toFixed(3)}`);
      if (lit < 1 || state != 'running' || !(peak > 0)) process.exitCode = 1;
    } finally {
      await browser.close();
      server.close();
    }
  })();
}
