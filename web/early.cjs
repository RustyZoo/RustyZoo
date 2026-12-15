// Checks the page's errors before the game's first frame, in headless Chromium, with a stub engine
// (no build, no game files): a stray error or rejection leaves the loading screen alone, which still
// hides at the first frame; only the engine's end or abort stops it; and a failed read of the
// imported files at Play shows the message and leaves Play usable; and the page's sound node (what
// SDL's script processor becomes, web/audio.js) plays what its callback gives, in an AudioWorklet,
// once the page has had a click (the context is suspended first, as a browser that needs a gesture leaves it).
// usage: node web/early.cjs
// Needs what web/smoke.cjs needs.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, load } = require('./smoke.cjs');

const STUB = `
window.FS = { mkdir() {}, mount() {}, writeFile() {} };
Module.ccall = () => true;
Module.callMain = () => { window.ending = true; };
Module.onRuntimeInitialized();
`;
let failed = false;
const check = (what, ok) => {
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  failed ||= !ok;
};
const gone = (page, id) => page.waitForSelector(id, { state: 'hidden', timeout: 3000 }).then(() => true, () => false);
const shown = (page, id) => page.waitForSelector(id, { state: 'visible', timeout: 3000 }).then(() => true, () => false);

(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'rustyzoo-early-'));
  const [web, game] = ['web', 'game'].map((n) => fs.mkdirSync(path.join(tmp, n)) ?? path.join(tmp, n));
  for (const f of ['index.html', 'files.js', 'audio.js']) fs.copyFileSync(path.join(__dirname, f), path.join(web, f));
  fs.writeFileSync(path.join(web, 'rustyzoo-64.png'), 'x');
  fs.writeFileSync(path.join(web, 'rustyzoo.js'), STUB);
  fs.writeFileSync(path.join(game, 'zoo.ini'), '[a]\n');
  const server = await serve(web);
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  // A page of the stub engine with the game files imported, at the point of pressing Play.
  const ready = async () => {
    const page = await (await browser.newContext()).newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await load(page, game);
    return page;
  };
  // Presses Play and waits until the engine has started.
  const play = async (page) => {
    await page.click('#play');
    await page.waitForFunction(() => window.ending);
  };
  // Draws, as the game does at its first frame.
  const draw = (page) => page.evaluate(() => document.createElement('canvas').getContext('webgl2').drawArrays(4, 0, 0));
  try {
    let page = await ready();
    await play(page);
    await page.evaluate(() => {
      dispatchEvent(new ErrorEvent('error', { message: 'stray error' }));
      Promise.reject(new Error('stray rejection'));
    });
    await page.waitForTimeout(300);
    check('a stray error or rejection before the first frame leaves the loading screen alone', await page.isHidden('#stopped') && await page.isVisible('#boot'));
    await draw(page);
    check('the loading screen hides at the first frame', await gone(page, '#loading'));
    await page.context().close();

    for (const [what, stop] of [['the engine ends', () => Module.onExit(3)], ['the engine aborts', () => Module.onAbort('boom')]]) {
      page = await ready();
      await play(page);
      await page.evaluate(stop);
      check(`${what} before the first frame: the loading screen shows the stop`, await shown(page, '#stopped') && await page.isVisible('#back'));
      await page.context().close();
    }

    page = await ready();
    await page.evaluate(() => { window.importedFiles = async () => { throw new Error('storage cleared'); }; });
    await page.click('#play');
    check('the files cannot be read at Play: the message is shown', await shown(page, '#status') && /storage cleared/.test(await page.textContent('#status')));
    check('the files cannot be read at Play: Play is usable again', await page.waitForSelector('#play:not([disabled])', { timeout: 3000 }).then(() => true, () => false));
    await page.context().close();

    page = await ready();
    await page.evaluate(async () => {
      const context = new AudioContext();
      const node = context.createScriptProcessor(1024, 0, 2);
      window.audio = { context, node, blocks: 0 };
      node.onaudioprocess = (e) => {
        window.audio.blocks++;
        e.outputBuffer.getChannelData(1).fill(0.25);
      };
      node.connect(context.destination);
      // Headless Chromium starts a context running; a page's own is suspended until a gesture.
      await context.suspend();
    });
    await page.waitForTimeout(300);
    check('the sound context is suspended before the click', await page.evaluate(() => audio.context.state) == 'suspended');
    await page.mouse.click(5, 5);
    const played = await page.waitForFunction(() => window.audio.context.state == 'running' && window.audio.blocks > 3 && rustyzooAudio.peak > 0.2, null, { timeout: 5000 }).then(() => true, () => false);
    check('the sound node plays through an AudioWorklet after a click', played && await page.evaluate(() => !(audio.node instanceof ScriptProcessorNode) && rustyzooAudio.peak <= 0.25));
    await page.context().close();
  } finally {
    await browser.close();
    server.close();
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  process.exitCode = failed ? 1 : 0;
})();
