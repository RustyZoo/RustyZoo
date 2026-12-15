// Sends the bug reports of the game (F8) with `fetch`, since the web build has no sockets. It is a
// library of the Emscripten link (`.cargo/config.toml`), not a script of the page: the engine
// (src/crash/browser.rs) starts a post with `rustyzoo_post_start` and asks for its answer with
// `rustyzoo_post_poll`, at each turn of its loop. The server must answer the browser's preflight
// (CORS) for the page's origin. See docs/web.md.

addToLibrary({
  $posts: { last: 0, answers: {} },
  rustyzoo_post_start__deps: ['$posts', '$UTF8ToString'],
  // `request` is the JSON text {url, headers: ["Name: value"], seconds}; `body` the bytes to post.
  // Gives the number to ask the answer by.
  rustyzoo_post_start: (request, requestLength, body, bodyLength) => {
    const id = ++posts.last;
    const text = UTF8ToString(request, requestLength);
    // A copy: the engine's memory may move while the request goes on.
    const bytes = HEAPU8.slice(body, body + bodyLength);
    (async () => {
      let reason = '';
      try {
        const { url, headers, seconds } = JSON.parse(text);
        const head = {};
        for (const line of headers) {
          const at = line.indexOf(':');
          if (at > 0) head[line.slice(0, at).trim()] = line.slice(at + 1).trim();
        }
        const control = new AbortController();
        const timer = seconds > 0 ? setTimeout(() => control.abort(), seconds * 1000) : 0;
        try {
          const res = await fetch(url, { method: 'POST', headers: head, body: bytes, redirect: 'manual', signal: control.signal });
          if (!res.ok) reason = `server answered ${res.status}`;
        } catch (e) {
          reason = e.name === 'AbortError' ? 'no answer' : 'could not reach the server';
        } finally {
          clearTimeout(timer);
        }
      } catch (e) {
        reason = `bad request (${e.message || e})`;
      }
      posts.answers[id] = reason;
    })();
    return id;
  },
  rustyzoo_post_poll__deps: ['$posts', '$stringToUTF8'],
  // -1 while the post goes on; else 0 when the server took it, or the length of the reason
  // written in `why`.
  rustyzoo_post_poll: (id, why, whyCapacity) => {
    if (!(id in posts.answers)) return -1;
    const reason = posts.answers[id];
    delete posts.answers[id];
    return reason ? stringToUTF8(reason, why, whyCapacity) : 0;
  },
});
