// Checks that the user folder outlives the browser: a headless game saves itself, the browser
// closes, a second browser on the same profile lists the save and loads it, with the settings
// of the first. usage: node web/saves.cjs <built web dir> <game folder>
// Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, start } = require('./smoke.cjs');

const [dir, game] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/saves.cjs <built web dir> <game folder>');
  process.exit(2);
}
const SAVE = '/user/Saved Games/web.zoo';

// One browser on `profile`: the page with `args` and `script`, until a line matches `until`.
async function visit(server, profile, args, script, until) {
  const context = await chromium.launchPersistentContext(profile, { executablePath: process.env.CHROME });
  const lines = [];
  try {
    const page = await context.newPage();
    const query = `?args=${encodeURIComponent(args)}&script=${encodeURIComponent(script)}`;
    await start(page, server, query, game, lines);
    const deadline = Date.now() + 120000;
    while (!lines.some((l) => until.test(l)) && Date.now() < deadline) await page.waitForTimeout(200);
    await page.waitForTimeout(1000);
    const saves = await page.evaluate(() => { try { return FS.readdir('/user/Saved Games'); } catch { return []; } });
    return { lines, saves };
  } finally {
    await context.close();
  }
}

(async () => {
  const server = await serve(dir);
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'rustyzoo-web-'));
  try {
    const a = await visit(server, profile, 'maps/default.zoo --headless --passes 20 --clock 20', `5 save ${SAVE}\n`, /exit|abort/);
    for (const l of a.lines) console.log(`a: ${l}`);
    const b = await visit(server, profile, 'maps/default.zoo --headless --passes 20 --clock 20', `5 load ${SAVE}\n`, /exit|abort/);
    for (const l of b.lines) console.log(`b: ${l}`);
    console.log(a.saves, b.saves);
  } finally {
    server.close();
    fs.rmSync(profile, { recursive: true, force: true });
  }
})();
