// Checks that the game sees the pointer where the cursor is, in headless Chromium: on the main
// menu it hovers around two of its entries (found by their colour) and compares the stretch
// where the entry lights up with the entry itself, framed and in full screen, at two window sizes
// and at device pixel ratios 1 and 2. Fails when the two are more than a few CSS pixels apart.
// usage: node web/pointer.cjs <built web dir> <game folder>
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const { chromium } = require('playwright-core');
const { serve } = require('./smoke.cjs');

const [dir, game] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/pointer.cjs <built web dir> <game folder>');
  process.exit(2);
}
const SIZES = [[1232, 953], [1440, 800]];
const TOLERANCE = 8;
const SPAN = Number(process.env.SPAN || 40);
let failed = false;

// Runs in the page: the PNG `b64` as the entries of the menu (yellow text rows: [left, top, right,
// bottom]) and, given a baseline, the number of pixels that differ from it within each entry.
const analyse = ({ b64, base, boxes }) => new Promise((ok) => {
  const load = (s) => new Promise((done) => { const i = new Image(); i.onload = () => { const c = new OffscreenCanvas(i.width, i.height); const g = c.getContext('2d'); g.drawImage(i, 0, 0); done(g.getImageData(0, 0, i.width, i.height)); }; i.src = `data:image/png;base64,${s}`; });
  load(b64).then((img) => {
    const { width: w, height: h, data: d } = img;
    const yellow = (x, y) => { const i = 4 * (y * w + x); return d[i] > 200 && d[i + 1] > 130 && d[i + 1] < 215 && d[i + 2] < 90; };
    // The mean green of the yellowish pixels of a box: the entry under the pointer is lighter.
    const green = ([l, t, r, b]) => { let [n, sum] = [0, 0]; for (let y = t; y < b; y++) for (let x = l; x < r; x++) { const i = 4 * (y * w + x); if (d[i] > 200 && d[i + 1] > 130 && d[i + 2] < 130) { n++; sum += d[i + 1]; } } return n > 10 ? sum / n : 0; };
    if (base) { ok(boxes.map((box) => green(box))); return; }
    // Rows with yellow text in the middle of the picture, grouped; each group's extent in x.
    const rows = [];
    for (let y = 0; y < h; y++) { let [lo, hi, n] = [w, 0, 0]; for (let x = Math.floor(w * 0.3); x < w * 0.7; x++) if (yellow(x, y)) { n++; lo = Math.min(lo, x); hi = x; } rows.push(n > 3 ? [lo, hi] : null); }
    const out = [];
    for (let y = 0, s = -1; y <= h; y++) {
      if (y < h && rows[y]) { if (s < 0) s = y; } else if (s >= 0) {
        const part = rows.slice(s, y);
        out.push([Math.min(...part.map((r) => r[0])), s, Math.max(...part.map((r) => r[1])) + 1, y]);
        s = -1;
      }
    }
    // The entries are the wide, low rows in the lower half (the logo above is yellow too).
    ok(out.filter((box) => box[2] - box[0] > w * 0.07 && box[3] - box[1] >= h * 0.009 && box[3] - box[1] < 24 && box[1] > h * 0.5 && green(box) < 195));
  });
});

(async () => {
  const server = await serve(dir, game);
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    for (const dpr of (process.env.DPRS || '1,2').split(',').map(Number)) for (const [vw, vh] of SIZES.slice(0, Number(process.env.SIZES || 2))) {
      const context = await browser.newContext({ viewport: { width: vw, height: vh }, deviceScaleFactor: dpr });
      const page = await context.newPage();
      page.on('pageerror', (e) => console.log(`pageerror: ${e.message}`));
      await page.goto(`${base}/?files=${encodeURIComponent(`${base}/game/`)}`);
      await page.waitForSelector('#play:not([disabled])');
      await page.click('#play');
      await page.waitForFunction(() => document.getElementById('loading').hidden, null, { timeout: 120000 });
      await page.waitForTimeout(1500);
      const full = () => page.evaluate(() => document.fullscreenElement?.id === 'canvas');
      const until = (want) => page.waitForFunction((w) => (document.fullscreenElement?.id === 'canvas') === w, want, { timeout: 15000 }).catch(() => {});
      // Which state the game is in now (the trials start in full screen, the full game as its ini says).
      for (const [want, button] of (process.env.STATES || 'full,framed,button,framed').split(',').map((v) => [v !== 'framed', v === 'button'])) {
        for (let i = 0; i < 3 && (await full()) !== want; i++) { if (button) await page.click('#fullscreen'); else await page.keyboard.press('Alt+Enter'); await until(want); await page.waitForTimeout(2500); }
        const what = `dpr ${dpr} window ${vw}x${vh} ${want ? (button ? 'full screen by the button' : 'full screen') : 'framed'}`;
        const canvas = page.locator('#canvas');
        const rect = await canvas.evaluate((c) => { const r = c.getBoundingClientRect(); return [r.left, r.top, r.width, r.height, c.width, c.height, c.getAttribute('style')]; });
        const [x0, y0, cw, ch] = rect;
        // A point of the page that no entry is under (the top left corner of the canvas).
        const park = () => page.mouse.move(x0 + 3, y0 + 3);
        const snap = async () => (await canvas.screenshot()).toString('base64');
        // The intro and the loading screen come first (Escape skips a picture): wait for the menu.
        let [still, entries] = [null, []];
        for (let i = 0; i < 40 && entries.length < 4; i++) {
          await park(); await page.waitForTimeout(1500);
          still = await snap();
          entries = await page.evaluate(analyse, { b64: still });
          if (entries.length < 4) await page.keyboard.press('Escape');
        }
        if (entries.length < 4) { console.log(`FAIL: ${what}: the menu is not found (${entries.length} entries)`); failed = true; await context.close(); continue; }
        if (process.env.DEBUG) console.log(what, JSON.stringify(rect.slice(0, 6)), JSON.stringify(entries));
        if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${what.replace(/ /g, '-')}.png` });
        const calm = {};
        for (const e of entries) [calm[e.join()]] = await page.evaluate(analyse, { b64: still, base: true, boxes: [e] });
        const k = dpr;
        const results = [];
        for (const e of [entries[0], entries[entries.length - 1]]) {
          const [l, t, r, b] = e.map((v) => v / k);
          const lit = async (px, py) => {
            await page.mouse.move(x0 + px, y0 + py); await page.waitForTimeout(160);
            const [n] = await page.evaluate(analyse, { b64: await snap(), base: true, boxes: [e] });
            return n > calm[e.join()] + 12;
          };
          // The stretch of y, then of x, where the entry lights up.
          const stretch = async (from, to, step, at) => {
            const hits = [];
            for (let v = from; v <= to; v += step) if (await at(v)) hits.push(v);
            return hits.length ? [hits[0], hits[hits.length - 1]] : null;
          };
          const cx = (l + r) / 2, cy = (t + b) / 2;
          const sy = await stretch(Math.max(2, cy - SPAN), Math.min(ch - 2, cy + SPAN), 4, (v) => lit(cx, v));
          const sx = await stretch(Math.max(2, cx - SPAN), Math.min(cw - 2, cx + SPAN), 12, (v) => lit(v, cy));
          results.push({ entry: [l, t, r, b].map(Math.round), dy: sy && (sy[0] + sy[1]) / 2 - cy, dx: sx && (sx[0] + sx[1]) / 2 - cx, sy, sx });
        }
        await park();
        const bad = results.some((r) => r.dy === null || r.dx === null || Math.abs(r.dy) > TOLERANCE || Math.abs(r.dx) > TOLERANCE);
        console.log(`${bad ? 'FAIL' : 'ok'}: ${what}: canvas ${cw.toFixed(0)}x${ch.toFixed(0)} css, ${rect[4]}x${rect[5]} backing; offsets (dx, dy) ${results.map((r) => `(${r.dx}, ${r.dy})`).join(' ')}${process.env.DEBUG ? ` ${JSON.stringify(results)}` : ''}`);
        failed ||= bad;
      }
      await context.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = failed ? 1 : 0;
})();
