// Sends the bug reports of the game (F8) with `fetch`: the web build has no sockets. The engine
// (src/crash/browser.rs) leaves the body in a file of its memory file system, calls `rustyzooPost`
// with the request, and looks at `rustyzooPostState` until it says how it ended. The server must
// answer the browser's preflight (CORS) for the page's origin. See docs/web.md.
'use strict';

(() => {
  // '' while the request goes on, 'ok' when the server took it, else why not.
  let state = '';

  window.rustyzooPost = ({ url, headers, seconds, file }) => {
    state = '';
    const control = new AbortController();
    const timer = seconds > 0 ? setTimeout(() => control.abort(), seconds * 1000) : 0;
    const head = {};
    for (const line of headers) {
      const at = line.indexOf(':');
      if (at > 0) head[line.slice(0, at).trim()] = line.slice(at + 1).trim();
    }
    let body;
    try {
      // Read now: the engine removes the file when it is done.
      body = Module.FS.readFile(file);
    } catch (e) {
      state = `no body (${e.message || e})`;
      clearTimeout(timer);
      return;
    }
    fetch(url, { method: 'POST', headers: head, body, redirect: 'manual', signal: control.signal })
      .then((res) => { state = res.ok ? 'ok' : `server answered ${res.status}`; })
      .catch((e) => { state = e.name === 'AbortError' ? 'no answer' : `the browser could not reach the server (${e.message || e})`; })
      .finally(() => clearTimeout(timer));
  };

  window.rustyzooPostState = () => state;
})();
