// Checks that the user folder outlives the browser: a headless game saves itself, the browser
// closes, a second browser on the same profile lists the save and loads it, with the settings
// of the first. usage: node web/saves.cjs <built web dir> <game folder>
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, pick } = require('./smoke.cjs');

const [dir, game] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/saves.cjs <built web dir> <game folder>');
  process.exit(2);
}
const SAVE = '/user/Saved Games/web.zoo';
const kept = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'rustyzoo-export-')), 'web.zoo');

// One browser on `profile`: the page with `args` and `script`, until a line matches `until`.
// `forget` presses the forget button before the game starts; the save, if any, is exported after
// into `kept`, else `kept` is imported.
async function visit(server, profile, args, script, until, forget = false) {
  const context = await chromium.launchPersistentContext(profile, { executablePath: process.env.CHROME });
  const lines = [];
  try {
    const page = await context.newPage();
    const query = `?args=${encodeURIComponent(args)}&script=${encodeURIComponent(script)}`;
    page.on('console', (m) => lines.push(m.text()));
    page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
    await page.goto(`http://127.0.0.1:${server.address().port}/${query}`);
    if (forget) {
      await page.click('#forget');
      await waitFor(page, lines, /forgotten/);
    }
    await pick(page, game);
    await waitFor(page, lines, until);
    await page.waitForTimeout(1000);
    const saves = await page.evaluate(() => FS.readdir('/user/Saved Games'));
    let exported = -1;
    if (saves.includes('web.zoo')) {
      await page.focus('#list');
      await page.selectOption('#list', 'web.zoo');
      const [download] = await Promise.all([page.waitForEvent('download'), page.click('#export')]);
      await download.saveAs(kept);
      exported = fs.statSync(kept).size;
    } else if (fs.existsSync(kept)) {
      await page.setInputFiles('#import', kept);
      await waitFor(page, lines, /imported/);
    }
    const imported = await page.evaluate(() => FS.readdir('/user/Saved Games'));
    return { lines, saves, exported, imported };
  } finally {
    await context.close();
  }
}

// Waits up to two minutes for a line of the page that matches `re`.
async function waitFor(page, lines, re) {
  const deadline = Date.now() + 120000;
  while (!lines.some((l) => re.test(l)) && Date.now() < deadline) await page.waitForTimeout(200);
}

(async () => {
  const server = await serve(dir);
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'rustyzoo-web-'));
  const run = '--headless --passes 60 --clock 20';
  let failed = false;
  const check = (what, ok, lines) => {
    console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
    if (!ok) lines.forEach((l) => console.log(`  ${l}`));
    failed ||= !ok;
  };
  try {
    // The first start plays the first tutorial (and writes that it did), which saves itself.
    const a = await visit(server, profile, run, `40 save ${SAVE}\n`, /pass 59 /);
    const saved = a.lines.findIndex((l) => l.endsWith(`menu game saved ${SAVE}`));
    check('the first visit plays the tutorial', a.lines.some((l) => / menu game start scenario /.test(l)), a.lines);
    check('the game is saved and stored', saved >= 0 && a.lines.slice(saved).includes('rustyzoo-web: user folder stored'), a.lines);
    // The second, in a new browser on the same profile: the menu, then the save.
    const b = await visit(server, profile, run, `40 load ${SAVE}\n`, /pass 59 /);
    check('the save is listed', b.saves.includes('web.zoo'), b.saves);
    check('the settings are kept: no tutorial again', !b.lines.some((l) => / menu game start scenario /.test(l)), b.lines);
    check('the save loads', b.lines.some((l) => l.endsWith(`menu game start load ${SAVE}`)), b.lines);
    check('the save exports', b.exported > 1000, [`${b.exported} bytes`]);
    // The third forgets everything first: the tutorial again, no save.
    const c = await visit(server, profile, run, '', /pass 59 /, true);
    check('forget removes the save', !c.saves.includes('web.zoo'), c.saves);
    check('forget removes the settings', c.lines.some((l) => / menu game start scenario /.test(l)), c.lines);
    check('the exported save imports', c.imported.includes('web.zoo'), c.imported);
  } finally {
    server.close();
    fs.rmSync(profile, { recursive: true, force: true });
    fs.rmSync(path.dirname(kept), { recursive: true, force: true });
  }
  process.exitCode = failed ? 1 : 0;
})();
