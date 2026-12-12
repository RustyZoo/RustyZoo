// Boots the web build in headless Chromium on a game folder and saves what the page shows; fails
// when the canvas stays black.
// usage: node web/smoke.cjs <built web dir> <game folder> <out.png> [seconds]
// Needs `playwright-core` (NODE_PATH) and its Chromium, or another one named by $CHROME. Never run by CI: it needs game files.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright-core');

const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };

// Serves the folder `dir` on a free local port.
async function serve(dir) {
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://x');
    const file = path.join(dir, url.pathname === '/' ? 'index.html' : path.normalize(url.pathname));
    fs.readFile(file, (err, body) => {
      res.writeHead(err ? 404 : 200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream' });
      res.end(err ? '' : body);
    });
  }).listen(0, '127.0.0.1');
  await new Promise((ok) => server.on('listening', ok));
  return server;
}

// Opens the page of `server` with `query` and picks the game folder `game` (a link is followed:
// Chromium picks nothing in a link to a folder). The page's output goes into `lines`.
async function start(page, server, query, game, lines) {
  page.on('console', (m) => lines.push(m.text()));
  page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
  await page.goto(`http://127.0.0.1:${server.address().port}/${query}`);
  await page.setInputFiles('#folder', fs.realpathSync(game));
}

module.exports = { serve, start };

if (require.main === module) {
  const [dir, game, out, seconds = '20'] = process.argv.slice(2);
  if (!out) {
    console.error('usage: node web/smoke.cjs <built web dir> <game folder> <out.png> [seconds]');
    process.exit(2);
  }
  (async () => {
    const server = await serve(dir);
    const browser = await chromium.launch({ executablePath: process.env.CHROME });
    try {
      const page = await browser.newPage({ viewport: { width: 1024, height: 900 } });
      const lines = [];
      await start(page, server, '', game, lines);
      await page.waitForTimeout(Number(seconds) * 1000);
      const shot = await page.locator('#canvas').screenshot({ path: out });
      // The share of pixels that are not black, counted by the page itself.
      const [size, lit] = await page.evaluate(async (b64) => {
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
      for (const l of lines) console.log(l);
      console.log(`canvas ${size} ${lit.toFixed(1)}% lit`);
      if (lit < 1) process.exitCode = 1;
    } finally {
      await browser.close();
      server.close();
    }
  })();
}
