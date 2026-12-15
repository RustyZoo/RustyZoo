// Checks the loading screen and the framed game page in headless Chromium. For each language, once
// with the game files imported through the page and once read over HTTP (`?files=`, a local
// server), it starts once (which records what the start reads), then follows the bar of a second start from Play until the loading screen is gone, then checks that the page
// fits the window without scrollbars at three sizes, the game filling its frame, and that the Full
// screen button works. An engine that stops before its first frame must leave the error and the
// way back to the launcher.
// With a pictures folder it saves the loading screen half way, the page and the error.
// usage: node web/loading.cjs <built web dir> <game folder> [pictures folder]
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, load } = require('./smoke.cjs');
// The blocks the page recorded for the next start, in all.
const recorded = (page) => page.evaluate(() => {
  const k = Object.keys(localStorage).find((n) => n.startsWith('rustyzoo.start.'));
  return k ? JSON.parse(localStorage.getItem(k)).reduce((n, run) => n + run[2], 0) : 0;
});

const [dir, game, pictures] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/loading.cjs <built web dir> <game folder> [pictures folder]');
  process.exit(2);
}
let failed = false;
const check = (what, ok, more = []) => {
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  if (!ok) more.forEach((l) => console.log(`  ${l}`));
  failed ||= !ok;
};
const shot = (page, name) => pictures && page.screenshot({ path: path.join(pictures, name) });
// How long a read of the game files waits, to give the bar time to move.
const SLOW = 60;
const SIZES = [[1232, 953], [1920, 1080], [1366, 768]];

// A page of `browser` in `lang` at `query`, with the reads of the game files made slow once
// `window.slow` is set.
async function open(browser, base, lang, query) {
  const context = await browser.newContext({ viewport: { width: SIZES[0][0], height: SIZES[0][1] } });
  await context.addInitScript((l) => localStorage.setItem('rustyzoo.lang', l), lang);
  await context.addInitScript((ms) => {
    // The engine's reads are synchronous requests, the reads in advance are Blob and Response
    // reads: each waits `ms` while `window.slow` is set.
    const send = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.send = function (...args) {
      if (window.slow) for (const end = performance.now() + ms; performance.now() < end;);
      return send.apply(this, args);
    };
    for (const C of [Blob, Response]) {
      const read = C.prototype.arrayBuffer;
      C.prototype.arrayBuffer = async function () {
        if (window.slow) await new Promise((ok) => setTimeout(ok, ms));
        return read.call(this);
      };
    }
  }, SLOW);
  const page = await context.newPage();
  const lines = [];
  page.on('console', (m) => lines.push(m.text()));
  page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
  await page.goto(`${base}/${query}`);
  return { context, page, lines };
}

// Presses Play and follows the screen until it is hidden (two minutes at most): the values of the
// bar and the stage texts, with a picture when the bar is half way.
async function follow(page, name) {
  await page.evaluate(() => { window.slow = true; });
  await page.click('#play');
  const seen = { values: [], stages: new Set(), shot: false };
  const start = Date.now();
  while (Date.now() - start < 120000) {
    const s = await page.evaluate(() => ({
      hidden: document.getElementById('loading').hidden,
      waiting: document.getElementById('game').hidden,
      value: document.getElementById('boot').hasAttribute('value') ? document.getElementById('boot').value : -1,
      stage: document.getElementById('stage-text').textContent,
    }));
    if (s.hidden) break;
    if (s.waiting) continue;
    seen.values.push(s.value);
    seen.stages.add(s.stage);
    if (!seen.shot && s.value >= 0.4 && s.value < 1) {
      seen.shot = true;
      await shot(page, `loading-${name}.png`);
    }
    await page.waitForTimeout(100);
  }
  await page.evaluate(() => { window.slow = false; });
  return seen;
}

// The page fits: no scrollbar, the frame and the canvas inside the window.
const fits = (page) => page.evaluate(() => {
  const [w, h] = [innerWidth, innerHeight];
  const root = document.documentElement;
  const inside = (el) => { const r = el.getBoundingClientRect(); return r.left >= 0 && r.top >= 0 && r.right <= w && r.bottom <= h; };
  const c = document.getElementById('canvas').getBoundingClientRect();
  const stage = document.getElementById('stage');
  return {
    fills: c.width >= stage.clientWidth - 9 || c.height >= stage.clientHeight - 9,
    scrolls: root.scrollWidth > w || root.scrollHeight > h || document.body.scrollWidth > w || document.body.scrollHeight > h,
    inside: ['panel', 'bar', 'canvas'].every((id) => inside(document.getElementById(id))),
    canvas: `${Math.round(c.width)}x${Math.round(c.height)}`,
    ratio: Math.abs(c.width / c.height - document.getElementById('canvas').width / document.getElementById('canvas').height) < 0.01,
  };
});

(async () => {
  const server = await serve(dir, game);
  const base = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    for (const mode of ['import', 'served']) {
      for (const lang of ['en', 'fr']) {
        const what = `${mode} ${lang}`;
        const { context, page, lines } = await open(browser, base, lang, mode === 'served' ? `?files=${encodeURIComponent(`${base}/game/`)}` : '');
        if (mode === 'import') await load(page, game); else await page.waitForSelector('#play:not([disabled])');
        // A first start records what it reads; the second reads that in advance, while the screen moves.
        await page.click('#play');
        await page.waitForFunction(() => document.getElementById('loading').hidden, null, { timeout: 120000 });
        await page.waitForFunction(() => Object.keys(localStorage).some((k) => k.startsWith('rustyzoo.start.')), null, { timeout: 60000 });
        const first = await recorded(page);
        await page.reload();
        if (mode === 'import') await load(page, game); else await page.waitForSelector('#play:not([disabled])');
        const start = Date.now();
        const seen = await follow(page, `${mode}-${lang}`);
        console.log(`${what}: loading screen for ${((Date.now() - start) / 1000).toFixed(1)} s, ${lines.filter((l) => /first frame/.test(l)).join()}`);
        const bars = seen.values.filter((v) => v >= 0);
        check(`${what}: the bar moves with the reads`, bars.length > 5 && bars.some((v) => v > 0.3 && v < 0.9) && bars.every((v, i) => !i || v >= bars[i - 1]), [JSON.stringify(seen.values)]);
        check(`${what}: the stage is named`, seen.stages.size > 0 && [...seen.stages].every(Boolean), [...seen.stages]);
        check(`${what}: the bar reaches the end`, (await page.$eval('#boot', (b) => b.value)) === 1);
        await page.waitForTimeout(800);
        check(`${what}: the screen is gone`, await page.isHidden('#loading'), lines.slice(-10));
        // The trial's settings start it in full screen: Alt+Enter, the game's own switch, leaves it.
        const full = () => page.evaluate(() => document.fullscreenElement?.id === 'canvas');
        const until = (want) => page.waitForFunction((w) => (document.fullscreenElement?.id === 'canvas') === w, want, { timeout: 15000 }).catch(() => {});
        check(`${what}: the game starts in full screen, alone`, await full());
        await shot(page, `fullscreen-${mode}-${lang}.png`);
        await page.keyboard.press('Alt+Enter');
        await until(false);
        check(`${what}: Alt+Enter leaves full screen`, !(await full()));
        if (mode === 'import') {
          for (const [w, h] of SIZES) {
            await page.setViewportSize({ width: w, height: h });
            await page.waitForTimeout(500);
            const f = await fits(page);
            check(`${what}: the page fits ${w}x${h} (canvas ${f.canvas})`, !f.scrolls && f.inside && f.ratio && f.fills, [JSON.stringify(f)]);
            if (lang === 'en' || w === SIZES[0][0]) await shot(page, `page-${lang}-${w}x${h}.png`);
          }
          // A game larger than the window is scaled down, its ratio kept.
          await page.evaluate(() => { Object.assign(document.getElementById('canvas'), { width: 1600, height: 1200 }); });
          const big = await fits(page);
          check(`${what}: a 1600x1200 game is scaled down to fit (canvas ${big.canvas})`, !big.scrolls && big.inside && big.ratio && big.fills, [JSON.stringify(big)]);
          await page.evaluate(() => { Object.assign(document.getElementById('canvas'), { width: 800, height: 600 }); });
          await page.setViewportSize({ width: SIZES[0][0], height: SIZES[0][1] });
          await page.click('#fullscreen');
          await until(true);
          check(`${what}: the Full screen button shows only the game`, await full());
        }
        // A start that read ahead keeps its record, so that the start after it reads ahead too.
        const second = await recorded(page);
        await page.reload();
        if (mode === 'import') await load(page, game); else await page.waitForSelector('#play:not([disabled])');
        await page.click('#play');
        await page.waitForFunction(() => document.getElementById('loading').hidden, null, { timeout: 120000 });
        const third = await recorded(page);
        check(`${what}: a start that read ahead records what it read again`, first > 0 && second > 0 && third === second, [`${first},${second},${third}`]);
        await context.close();
      }
    }
    for (const lang of ['en', 'fr']) {
      const { context, page, lines } = await open(browser, base, lang, `?files=${encodeURIComponent(`${base}/game/`)}&args=nosuchmap.zoo`);
      await page.waitForSelector('#play:not([disabled])');
      await page.click('#play');
      await page.waitForSelector('#stopped:not([hidden])', { timeout: 60000 }).catch(() => {});
      const what = `a game that stops, ${lang}`;
      check(`${what}: the error is shown`, await page.isVisible('#stopped') && await page.isVisible('#back') && await page.isHidden('#boot'), lines.slice(-10));
      console.log(`  ${await page.textContent('#stopped')}`);
      await shot(page, `stopped-${lang}.png`);
      await page.click('#back');
      await page.waitForSelector('#launcher:not([hidden])');
      check(`${what}: the link goes back to the launcher`, await page.isVisible('#play') && !(await page.url()).includes('args='));
      await context.close();
    }
  } finally {
    await browser.close();
    server.close();
  }
  process.exitCode = failed ? 1 : 0;
})();
