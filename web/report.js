// Sends the bug reports of the game (F8) with `fetch`, since the web build has no sockets. It is a
// library of the Emscripten link (`.cargo/config.toml`), not a script of the page: the engine
// (src/crash/browser.rs) calls `rustyzoo_post`, which JSPI suspends until the answer is in. The
// server must answer the browser's preflight (CORS) for the page's origin. See docs/web.md.

addToLibrary({
  rustyzoo_post__async: true,
  rustyzoo_post__deps: ['$UTF8ToString', '$stringToUTF8'],
  // `request` is the JSON text {url, headers: ["Name: value"], seconds}; `body` the bytes to post.
  // Gives the length of the reason written in `why` when the post failed, 0 when the server took it.
  rustyzoo_post: async (request, requestLength, body, bodyLength, why, whyCapacity) => {
    let reason = '';
    try {
      const { url, headers, seconds } = JSON.parse(UTF8ToString(request, requestLength));
      const head = {};
      for (const line of headers) {
        const at = line.indexOf(':');
        if (at > 0) head[line.slice(0, at).trim()] = line.slice(at + 1).trim();
      }
      const control = new AbortController();
      const timer = seconds > 0 ? setTimeout(() => control.abort(), seconds * 1000) : 0;
      try {
        // A copy: the engine's memory may move while the request goes on.
        const res = await fetch(url, { method: 'POST', headers: head, body: HEAPU8.slice(body, body + bodyLength), redirect: 'manual', signal: control.signal });
        if (!res.ok) reason = `server answered ${res.status}`;
      } catch (e) {
        reason = e.name === 'AbortError' ? 'no answer' : `the browser could not reach the server (${e.message || e})`;
      } finally {
        clearTimeout(timer);
      }
    } catch (e) {
      reason = `bad request (${e.message || e})`;
    }
    return reason ? stringToUTF8(reason, why, whyCapacity) : 0;
  },
});
