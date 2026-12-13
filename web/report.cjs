// Checks the bug report (F8) of the web build in headless Chromium against a local stub of the
// report server: the form opens in the game's frame, Send makes the browser's preflight and then
// post the envelope (with the text, the email and the log) to the stub, the thank-you dialog shows
// and OK closes it; a server that answers 500, and one that sends no CORS headers, give a form
// that says the report was not sent. Nothing is sent anywhere else.
// usage: node web/report.cjs <built web dir> <game folder> [pictures folder]
// The page must be built with RUSTYZOO_CRASH_DSN=http://testkey@127.0.0.1:18089/1 (the stub's
// address). Needs what web/smoke.cjs needs. Never run by CI: it needs game files.
const fs = require('fs');
const http = require('http');
const path = require('path');
const { chromium } = require('playwright-core');
const { serve, pick } = require('./smoke.cjs');

const [dir, game, pictures] = process.argv.slice(2);
if (!game) {
  console.error('usage: node web/report.cjs <built web dir> <game folder> [pictures folder]');
  process.exit(2);
}
const PORT = 18089;
let failed = false;
const check = (what, ok, more = []) => {
  console.log(`${ok ? 'ok' : 'FAIL'}: ${what}`);
  if (!ok) [].concat(more).forEach((l) => console.log(`  ${l}`));
  failed ||= !ok;
};

// The stub: `mode` is `ok`, `500` or `nocors`; `origin` the one origin it allows; `wait` a delay
// before it answers a post. `seen` has every request it got.
const seen = [];
const stub = { mode: 'ok', origin: '', wait: 0 };
const server$ = () => http.createServer((req, res) => {
  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('end', () => {
    seen.push({ method: req.method, url: req.url, headers: req.headers, body: Buffer.concat(chunks) });
    const cors = stub.mode === 'nocors' ? {} : {
      'access-control-allow-origin': stub.origin,
      'access-control-allow-headers': 'content-type, x-sentry-auth',
      'access-control-allow-methods': 'POST',
    };
    if (req.method === 'OPTIONS') return res.writeHead(204, cors).end();
    setTimeout(() => res.writeHead(stub.mode === '500' ? 500 : 200, cors).end('{}'), stub.wait);
  });
}).listen(PORT, '127.0.0.1');

// The envelope's items: [header, payload text]; a payload is the next line, or `length` bytes.
function items(body) {
  const line = (at) => {
    const end = body.indexOf(10, at);
    return [body.subarray(at, end).toString('utf8'), end + 1];
  };
  let [, at] = line(0);
  const out = [];
  while (at < body.length) {
    let head;
    [head, at] = line(at);
    const h = JSON.parse(head);
    const end = h.length === undefined ? body.indexOf(10, at) : at + h.length;
    out.push([h, body.subarray(at, end).toString('utf8')]);
    at = end + 1;
  }
  return out;
}

(async () => {
  const stubServer = server$();
  const server = await serve(dir);
  stub.origin = `http://127.0.0.1:${server.address().port}`;
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const page = await browser.newPage({ viewport: { width: 1232, height: 953 }, locale: 'en-US' });
    const lines = [];
    page.on('console', (m) => lines.push(m.text()));
    page.on('pageerror', (e) => lines.push(`pageerror: ${e.message}`));
    await page.goto(`${stub.origin}/`);
    await pick(page, game);
    const canvas = page.locator('#canvas');
    const deadline = Date.now() + 120000;
    while (!lines.some((l) => /^pass [3-9] /.test(l)) && Date.now() < deadline) await page.waitForTimeout(200);
    // A click at the form's own coordinates (480 x 414), over the canvas the form fills.
    const click = async (x, y) => {
      const b = await canvas.boundingBox();
      await page.mouse.move(b.x + (b.width * x) / 480, b.y + (b.height * y) / 414);
      await page.waitForTimeout(400);
      await page.mouse.down();
      await page.waitForTimeout(400);
      await page.mouse.up();
      await page.waitForTimeout(400);
    };
    const shot = (name) => canvas.screenshot(pictures ? { path: path.join(pictures, name) } : {});
    const waitLine = async (re) => {
      const end = Date.now() + 30000;
      while (!lines.some((l) => re.test(l)) && Date.now() < end) await page.waitForTimeout(100);
    };
    const waitSeen = async (n) => {
      const end = Date.now() + 30000;
      while (seen.length < n && Date.now() < end) await page.waitForTimeout(100);
    };
    const game0 = await shot('game.png');
    // The form opens over the game, and takes the typing.
    await page.keyboard.press('F8');
    await page.waitForTimeout(1500);
    const form0 = await shot('form.png');
    check('F8 opens the form over the game', !form0.equals(game0));

    // A: the stub takes the report.
    stub.wait = 1500;
    await click(240, 130);
    await page.keyboard.type('It crashes when I build', { delay: 250 });
    await click(240, 211);
    await page.keyboard.type('player@example.com', { delay: 250 });
    await page.waitForTimeout(1000);
    await click(40, 240);
    await page.waitForTimeout(1000);
    await click(395, 387);
    await page.waitForTimeout(500);
    const sending = await shot('form-sending.png');
    await waitSeen(2);
    const [options, post] = seen;
    check('the browser asks first (preflight)', options?.method === 'OPTIONS' && options.url === '/api/1/envelope/', seen.map((r) => `${r.method} ${r.url}`));
    check('the preflight names the headers of the report', /content-type/.test(options?.headers['access-control-request-headers'] ?? '') && /x-sentry-auth/.test(options?.headers['access-control-request-headers'] ?? ''));
    check('the origin is the page\'s', options?.headers.origin === stub.origin, [options?.headers.origin]);
    check('then the report is posted', post?.method === 'POST' && post.url === '/api/1/envelope/', seen.map((r) => `${r.method} ${r.url}`));
    check('as an envelope with the key of the build', post?.headers['content-type'] === 'application/x-sentry-envelope' && /sentry_key=testkey/.test(post?.headers['x-sentry-auth'] ?? ''), [post?.headers['content-type'], post?.headers['x-sentry-auth']]);
    let parts = [];
    try { parts = items(post.body); } catch (e) { check('the body is an envelope', false, [String(e)]); }
    const event = parts.find(([h]) => h.type === 'event');
    const feedback = parts.find(([h]) => h.type === 'user_report');
    const log = parts.find(([h]) => h.type === 'attachment');
    check('the event has the text', JSON.parse(event?.[1] ?? '{}').extra?.report === 'It crashes when I build', [event?.[1]]);
    check('the event is from the web build', /emscripten/.test(JSON.parse(event?.[1] ?? '{}').tags?.system ?? ''), [event?.[1]]);
    check('the feedback has the email', JSON.parse(feedback?.[1] ?? '{}').email === 'player@example.com', [feedback?.[1]]);
    check('the log is attached when ticked', log?.[0].filename === 'warnings.txt', [JSON.stringify(log?.[0])]);
    check('no save without the box', parts.filter(([h]) => h.type === 'attachment').length === 1);
    await page.waitForTimeout(1500);
    const thanks = await shot('form-thanks.png');
    check('Sending is drawn while the report goes out', !sending.equals(form0));
    check('the thank-you dialog replaces it', !thanks.equals(sending));
    check('the page has no warning', !lines.some((l) => /not sent|pageerror/.test(l)), lines.filter((l) => /not sent|pageerror/.test(l)));
    await click(240, 270);
    await page.waitForTimeout(1500);
    const back = await shot('game-back.png');
    check('OK closes the dialog and the form, and the game is drawn again', !back.equals(thanks) && !back.equals(form0) && back.length > game0.length / 2, [`${back.length} bytes against ${game0.length}`]);

    // B: the server answers 500.
    stub.wait = 0;
    stub.mode = '500';
    await page.keyboard.press('F8');
    await page.waitForTimeout(1500);
    await click(240, 130);
    await page.keyboard.type('Second report', { delay: 250 });
    await click(40, 262);
    await click(395, 387);
    await waitLine(/bug report not sent/);
    const second = items(seen.filter((r) => r.method === 'POST').at(-1).body);
    check('the save is attached when ticked', second.some(([h]) => h.filename === 'zoo.zoo' && h.length > 1000), second.map(([h]) => JSON.stringify(h)));
    check('a refusal of the server is a warning', lines.some((l) => /bug report not sent: server answered 500/.test(l)), lines.slice(-5));
    await page.waitForTimeout(500);
    await shot('form-refused.png');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(1000);

    // C: a server without CORS headers: the browser refuses the answer.
    stub.mode = 'nocors';
    await page.keyboard.press('F8');
    await page.waitForTimeout(1500);
    await click(240, 130);
    await page.keyboard.type('Third report', { delay: 250 });
    await click(395, 387);
    await waitLine(/bug report not sent: could not reach/);
    check('a server that does not allow the origin is a warning', lines.some((l) => /bug report not sent: could not reach the server/.test(l)), lines.slice(-5));
    await shot('form-blocked.png');
    await page.keyboard.press('Escape');
    check('the game goes on', !lines.some((l) => /pageerror|Aborted/.test(l)), lines.slice(-5));
  } finally {
    await browser.close();
    server.close();
    stubServer.close();
  }
  if (failed) process.exitCode = 1;
})();
