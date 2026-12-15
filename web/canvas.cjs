// Checks the canvas and the window of the web build in headless Chromium, on a game folder read
// over HTTP (?files=), at two viewports and device pixel ratios: the canvas has the size of the
// page in device pixels (the trials start in full screen) and keeps it when the window is resized,
// its screenshot has that size and the engine's `game WxH` line is the game's size; the game's own
// cursor is the one over the canvas; the loop sleeps while the page is hidden and goes on when it is
// shown; no request fails and no console error shows but the listing of the languages, which a plain folder does not have.
// usage: node web/canvas.cjs <built web dir> <game folder>
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const { chromium } = require('playwright-core');
const { serve, litShare } = require('./smoke.cjs');

const [dir, game] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/canvas.cjs <built web dir> <game folder>');
  process.exit(2);
}
const VIEWPORTS = [{ width: 1000, height: 700, dpr: 2 }, { width: 1366, height: 768, dpr: 1 }];
let failed = false;
const check = (ok, what) => { console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`); failed ||= !ok; };

(async () => {
  const server = await serve(dir, game);
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    for (const { width, height, dpr } of VIEWPORTS) {
      const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: dpr });
      const page = await context.newPage();
      const [lines, bad] = [[], []];
      page.on('console', (m) => {
        lines.push(m.text());
        // A missing icon or file shows up only here ("Failed to load resource"), not as a request event.
        if (m.type() === 'error' && !m.location().url.endsWith('/langs.txt')) bad.push(`console error: ${m.text()} ${m.location().url}`);
      });
      page.on('pageerror', (e) => bad.push(`pageerror: ${e.message}`));
      page.on('requestfailed', (r) => { if (!r.url().endsWith('/langs.txt')) bad.push(`${r.failure().errorText} ${r.url()}`); });
      page.on('response', (r) => { if (r.status() >= 400 && !r.url().endsWith('/langs.txt')) bad.push(`${r.status()} ${r.url()}`); });
      // The draw calls, to see whether the game runs.
      await page.addInitScript(() => {
        window.draws = 0;
        for (const C of [WebGLRenderingContext, WebGL2RenderingContext]) for (const n of ['drawArrays', 'drawElements']) {
          const f = C.prototype[n];
          C.prototype[n] = function (...a) { window.draws++; return f.apply(this, a); };
        }
      });
      await page.goto(`${base}/?files=${encodeURIComponent(`${base}/game/`)}`);
      await page.waitForSelector('#play:not([disabled])');
      await page.click('#play');
      await page.waitForFunction(() => document.getElementById('loading').hidden, null, { timeout: 120000 });
      await page.waitForTimeout(4000);
      const what = `${width}x${height} at ${dpr}x`;
      const state = () => page.evaluate(() => {
        const c = document.getElementById('canvas');
        const r = c.getBoundingClientRect();
        return { w: c.width, h: c.height, css: [r.width, r.height], full: document.fullscreenElement === c, cursor: c.style.cursor, draws: window.draws };
      });
      // The canvas fills the page, in device pixels, whatever the window size or ratio.
      const full = async (w, h) => {
        const s = await state();
        check(s.full && s.w === Math.round(w * dpr) && s.h === Math.round(h * dpr) && s.css[0] === w && s.css[1] === h, `${what}: canvas ${s.w}x${s.h} backing, ${s.css.join('x')} css, full screen ${s.full}, for a page of ${w}x${h}`);
        const [size] = await litShare(page, await page.locator('#canvas').screenshot());
        check(size === `${s.w}x${s.h}`, `${what}: screenshot ${size}`);
      };
      await full(width, height);
      const sizes = lines.map((l) => /^game (\d+)x(\d+)/.exec(l)).filter(Boolean);
      check(sizes.length > 0 && sizes.every((m) => m[1] === '800' && m[2] === '600'), `${what}: ${sizes.map((m) => m[0]).join('; ') || 'no game line'}`);
      // The cursor over the canvas is the game's (a picture), not the browser's arrow.
      const { cursor } = await state();
      check(/^url\("data:image\/png;base64,/.test(cursor), `${what}: cursor ${cursor.slice(0, 40)}`);
      // The window is resized: the canvas follows.
      await page.setViewportSize({ width: width - 300, height: height - 200 });
      await page.waitForTimeout(2500);
      await full(width - 300, height - 200);
      // The loop sleeps while the page is hidden. Mouse moves redraw the menu when it runs.
      const hide = (hidden) => page.evaluate((h) => {
        for (const [k, v] of [['hidden', h], ['visibilityState', h ? 'hidden' : 'visible']]) Object.defineProperty(document, k, { value: v, configurable: true });
        document.dispatchEvent(new Event('visibilitychange'));
      }, hidden);
      const drawn = async () => {
        const before = (await state()).draws;
        for (let i = 0; i < 80; i++) { await page.mouse.move(60 + i * 4, 200 + (i % 5) * 40); await page.waitForTimeout(25); }
        return (await state()).draws - before;
      };
      const seen = await drawn();
      await hide(true);
      await page.waitForTimeout(1000);
      const slept = await drawn();
      await hide(false);
      await page.waitForTimeout(1000);
      const woke = await drawn();
      check(seen > 0 && slept === 0 && woke > 0, `${what}: draws while shown ${seen}, hidden ${slept}, shown again ${woke}`);
      check(bad.length === 0, `${what}: requests and errors: ${bad.join('; ') || 'none'}`);
      await context.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = failed ? 1 : 0;
})();
