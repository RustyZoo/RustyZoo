// The game files in the browser (see docs/web.md). An import copies the files the game reads, from
// a folder or a zip, into the origin private file system (OPFS) of the page; a start mounts them
// read-only at /zt, and the engine's reads take their blocks, read on demand and kept in a small
// cache. The same file system can read from an HTTP folder instead, with range requests.
'use strict';

const BLOCK = 256 * 1024;
const CACHE = 64 * 1024 * 1024;
// Written last by an import, so that an import cut short counts as none.
const READY = 'ready.json';

// A file picked or dropped: its path, its size and a stream of its bytes.
// Bytes [a, b) of the file at `url` (an HTTP folder, or a File's object URL) as a Uint8Array. The
// engine cannot wait for a read: this is a synchronous request with a range, which holds the page
// for its time. A server that ignores the range answers with the whole file.
function readSync(url, a, b) {
  const x = new XMLHttpRequest();
  x.open('GET', url, false);
  x.overrideMimeType('text/plain; charset=x-user-defined'); // the bytes as characters
  x.setRequestHeader('Range', `bytes=${a}-${b - 1}`);
  x.send();
  if (x.status !== 200 && x.status !== 206) throw new Error(`HTTP ${x.status}`);
  const [text, from] = [x.responseText, x.status === 206 ? 0 : a];
  const out = new Uint8Array(b - a);
  for (let i = 0; i < out.length; i++) out[i] = text.charCodeAt(from + i); // 0xF700 + byte: the byte
  return out;
}

const picked = (f, path) => ({ path, size: f.size, open: () => f.stream() });

// The files of a folder picked with <input webkitdirectory>.
function folderFiles(list) {
  return [...list].map((f) => picked(f, f.webkitRelativePath || f.name));
}

// The files of what was dropped (`entries`, taken from the drop event at once): folders, files, and
// the files inside a zip.
async function droppedFiles(entries) {
  const out = [];
  const walk = async (entry, path) => {
    if (entry.isDirectory) {
      const reader = entry.createReader();
      let batch;
      while ((batch = await new Promise((ok, no) => reader.readEntries(ok, no))).length) {
        for (const child of batch) await walk(child, `${path}${entry.name}/`);
      }
      return;
    }
    const f = await new Promise((ok, no) => entry.file(ok, no));
    out.push(...(/\.zip$/i.test(f.name) ? await zipFiles(f) : [picked(f, path + f.name)]));
  };
  for (const entry of entries.filter(Boolean)) await walk(entry, '');
  return out;
}

// The files of the zip `zip` (stored or deflated; zip64 too), read only when copied.
async function zipFiles(zip) {
  const view = async (at, n) => new DataView(await zip.slice(at, at + n).arrayBuffer());
  const from = Math.max(0, zip.size - 65557);
  const tail = await view(from, zip.size - from);
  let end = tail.byteLength - 22;
  while (end >= 0 && tail.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error(`${zip.name}: not a zip file`);
  let [count, size, at] = [tail.getUint16(end + 10, true), tail.getUint32(end + 12, true), tail.getUint32(end + 16, true)];
  if (end >= 20 && tail.getUint32(end - 20, true) === 0x07064b50) {
    const z = await view(Number(tail.getBigUint64(end - 12, true)), 56);
    [count, size, at] = [32, 40, 48].map((o) => Number(z.getBigUint64(o, true)));
  }
  const dir = await view(at, size);
  const out = [];
  for (let i = 0, p = 0; i < count && p + 46 <= dir.byteLength && dir.getUint32(p, true) === 0x02014b50; i++) {
    const method = dir.getUint16(p + 10, true);
    let [packed, length, local] = [20, 24, 42].map((o) => dir.getUint32(p + o, true));
    const [n, x, c] = [28, 30, 32].map((o) => dir.getUint16(p + o, true));
    const name = new TextDecoder().decode(new Uint8Array(dir.buffer, p + 46, n));
    // zip64: the values at 0xffffffff are in the extra field 1, in this order.
    for (let e = p + 46 + n; e + 4 <= p + 46 + n + x; e += 4 + dir.getUint16(e + 2, true)) {
      if (dir.getUint16(e, true) !== 1) continue;
      let q = e + 4;
      const next = (v) => (v === 0xffffffff ? Number(dir.getBigUint64((q += 8) - 8, true)) : v);
      [length, packed, local] = [next(length), next(packed), next(local)];
    }
    p += 46 + n + x + c;
    if (name.endsWith('/')) continue;
    out.push({
      path: name, size: length,
      open: async () => {
        if (method !== 0 && method !== 8) throw new Error(`${name}: compression method ${method} is not supported`);
        const h = await view(local, 30);
        const start = local + 30 + h.getUint16(26, true) + h.getUint16(28, true);
        const raw = zip.slice(start, start + packed).stream();
        return method ? raw.pipeThrough(new DecompressionStream('deflate-raw')) : raw;
      },
    });
  }
  return out;
}

// What an import keeps: { files, bytes }, or null when there is none.
async function stored() {
  try {
    const root = await navigator.storage.getDirectory();
    return JSON.parse(await (await (await root.getFileHandle(READY)).getFile()).text());
  } catch {
    return null;
  }
}

// Removes what an import kept.
async function forgetFiles() {
  const root = await navigator.storage.getDirectory();
  for (const name of [READY, 'zt']) await root.removeEntry(name, { recursive: true }).catch(() => {});
}

// Copies the files of `files` that the game reads (`needed`, the engine's own filter, see
// `install::needed`) into OPFS, from the folder that holds zoo.ini or zoodemo.ini (the shortest such
// path); `progress(done, total)` follows the bytes. Null, and nothing changed, when there is no
// such folder; what was kept before is replaced.
async function importFiles(files, needed, progress) {
  const ini = files.filter((f) => /(^|\/)zoo(demo)?\.ini$/i.test(f.path)).sort((a, b) => a.path.length - b.path.length)[0];
  if (!ini) return null;
  const top = ini.path.slice(0, ini.path.lastIndexOf('/') + 1);
  const chosen = files.filter((f) => f.path.startsWith(top) && needed(f.path.slice(top.length)));
  const total = chosen.reduce((n, f) => n + f.size, 0);
  await forgetFiles();
  const root = await navigator.storage.getDirectory();
  const zt = await root.getDirectoryHandle('zt', { create: true });
  let done = 0;
  const count = () => new TransformStream({ transform(chunk, out) { progress((done += chunk.length), total); out.enqueue(chunk); } });
  for (const f of chosen) {
    const parts = f.path.slice(top.length).split('/');
    let dir = zt;
    for (const part of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(part, { create: true });
    const out = await (await dir.getFileHandle(parts.at(-1), { create: true })).createWritable();
    await (await f.open()).pipeThrough(count()).pipeTo(out);
  }
  const kept = { files: chosen.length, bytes: total };
  const out = await (await root.getFileHandle(READY, { create: true })).createWritable();
  await out.write(JSON.stringify(kept));
  await out.close();
  navigator.storage.persist?.().catch(() => {}); // not awaited: Firefox waits for the player's answer
  return kept;
}

// The imported files: { path, size, read(from, to) } where read gives the bytes as a Uint8Array.
async function importedFiles() {
  const out = [];
  const walk = async (dir, path) => {
    for await (const [name, handle] of dir.entries()) {
      if (handle.kind === 'directory') {
        await walk(handle, `${path}${name}/`);
      } else {
        const f = await handle.getFile();
        let url = null;
        out.push({
          path: path + name, size: f.size,
          read: (a, b) => readSync(url ??= URL.createObjectURL(f), a, b),
          readAsync: async (a, b) => new Uint8Array(await f.slice(a, b).arrayBuffer()),
        });
      }
    }
  };
  await walk(await (await navigator.storage.getDirectory()).getDirectoryHandle('zt'), '');
  return out;
}

// The game languages of the HTTP folder `url`: [{ code, name }] from its `langs.txt` (`<code> <name>`
// lines), or null when it has none (the flat layout of `servedFiles`).
async function servedLangs(url) {
  const r = await fetch(`${url.endsWith('/') ? url : `${url}/`}langs.txt`);
  if (!r.ok) return null;
  const langs = (await r.text()).split('\n').filter((l) => l.includes(' ')).map((l) => ({ code: l.slice(0, l.indexOf(' ')), name: l.slice(l.indexOf(' ') + 1).trim() }));
  return langs.length ? langs : null;
}

// The files of the HTTP folder `url`, read with range requests. Flat layout: `files.txt` lists
// `<size> <path>` lines, as `find . -type f -printf '%s %P\n'` writes them, and a file is read at
// `<url><path>`. With `lang` (see `servedLangs`): `<lang>/files.txt` lists `<size> <sha1> <path>`
// lines and a file is read at `<url>blobs/<sha1>`. The page asks for listed files only.
async function servedFiles(url, lang) {
  const base = url.endsWith('/') ? url : `${url}/`;
  const name = lang ? `${lang}/files.txt` : 'files.txt';
  const list = await fetch(base + name);
  if (!list.ok) throw new Error(`${base}${name}: HTTP ${list.status}`);
  return (await list.text()).split('\n').filter((l) => l.includes(' ')).map((line) => {
    const [size, ...rest] = line.split(' ');
    const sha = lang ? rest.shift() : null;
    const path = rest.join(' ').replace(/^\.\//, '');
    const at = sha ? `${base}blobs/${encodeURIComponent(sha)}` : base + path.split('/').map(encodeURIComponent).join('/');
    const readAsync = async (a, b) => {
      const r = await fetch(at, { headers: { Range: `bytes=${a}-${b - 1}` } });
      if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
      const bytes = new Uint8Array(await r.arrayBuffer());
      return r.status === 206 ? bytes : bytes.slice(a, b);
    };
    return { path, size: Number(size), read: (a, b) => readSync(at, a, b), readAsync };
  });
}

// The file system of `files` for FS.mount: read-only, its file nodes carrying `lazy` (the file).
// A read takes the blocks it needs from the cache, and reads the ones it lacks first. `stats` counts.
// A read that fails is a warning (`warn`) and an EIO for the engine.
function lazyFs(FS, files, warn) {
  const [EINVAL, EIO, ENOENT, EPERM] = [28, 29, 44, 63];
  const cache = new Map();
  const stats = { cached: 0, read: 0, misses: 0 };
  // The runs of blocks the engine read, hit or miss, [file, first block, blocks], until `endTrace`;
  // `seen` holds their blocks (see `addBlock`).
  let trace = [];
  const seen = new Set();
  const nodes = [];
  const key = (node, block) => `${node.id}:${block}`;
  const refuse = () => { throw new FS.ErrnoError(EPERM); };
  const node_ops = {
    getattr: (node) => ({
      dev: 1, ino: node.id, mode: node.mode, nlink: 1, uid: 0, gid: 0, rdev: 0, size: node.size,
      atime: new Date(node.atime), mtime: new Date(node.mtime), ctime: new Date(node.ctime),
      blksize: 4096, blocks: Math.ceil(node.size / 4096),
    }),
    setattr() {},
    lookup() { throw new FS.ErrnoError(ENOENT); },
    readdir: (node) => ['.', '..', ...Object.keys(node.contents)],
    mknod: refuse, rename: refuse, unlink: refuse, rmdir: refuse, symlink: refuse,
  };
  const stream_ops = {
    read(stream, buffer, offset, length, position) {
      const node = stream.node;
      const end = Math.min(node.size, position + length);
      try {
        fill(node, position, length);
        if (trace) note(node, position, end);
      } catch (e) {
        warn(`rustyzoo-web: warning: cannot read ${node.name}: ${e.message || e}`);
        throw new FS.ErrnoError(EIO);
      }
      for (let at = position; at < end;) {
        const k = key(node, Math.floor(at / BLOCK));
        const block = cache.get(k);
        if (!block) throw new FS.ErrnoError(EIO);
        cache.delete(k);
        cache.set(k, block);
        const n = Math.min(BLOCK - (at % BLOCK), end - at);
        buffer.set(block.subarray(at % BLOCK, (at % BLOCK) + n), offset + at - position);
        at += n;
      }
      trim();
      return Math.max(0, end - position);
    },
    llseek(stream, offset, whence) {
      const at = offset + [0, stream.position, stream.node.size][whence];
      if (!(at >= 0)) throw new FS.ErrnoError(EINVAL);
      return at;
    },
  };
  const make = (parent, name, mode, file) => {
    const node = FS.createNode(parent, name, mode);
    Object.assign(node, { node_ops, stream_ops, contents: {}, size: file ? file.size : 4096, lazy: file });
    if (parent) parent.contents[name] = node;
    return node;
  };
  // Reads the blocks of `node` from `position` for `length` bytes that the cache lacks, a run of
  // missing blocks at a time.
  const fill = (node, position, length) => {
    const last = Math.floor((Math.min(node.size, position + length) - 1) / BLOCK);
    for (let i = Math.floor(position / BLOCK); i <= last; i++) {
      if (cache.has(key(node, i))) continue;
      let j = i;
      while (j < last && !cache.has(key(node, j + 1))) j++;
      const want = Math.min(node.size, (j + 1) * BLOCK) - i * BLOCK;
      const bytes = node.lazy.read(i * BLOCK, i * BLOCK + want);
      if (bytes.length !== want) throw new Error(`${node.name}: ${bytes.length} bytes read, ${want} asked`);
      store(node, i, j, bytes);
      stats.misses++;
      i = j;
    }
  };
  // Adds the blocks of `node` from `position` to `end` to the trace.
  const note = (node, position, end) => {
    for (let b = Math.floor(position / BLOCK); b * BLOCK < end; b++) addBlock(trace, seen, node.lazy.index, b);
  };
  // Keeps the blocks i..j of `node`, which `bytes` holds.
  const store = (node, i, j, bytes) => {
    for (let b = i; b <= j; b++) {
      if (cache.has(key(node, b))) continue;
      const block = bytes.slice((b - i) * BLOCK, (b - i + 1) * BLOCK);
      cache.set(key(node, b), block);
      stats.cached += block.length;
      stats.read += block.length;
    }
  };
  // Drops the blocks used least recently while the cache is too big.
  const trim = () => {
    for (const [k, block] of cache) {
      if (stats.cached <= CACHE) break;
      cache.delete(k);
      stats.cached -= block.length;
    }
  };
  // Reads the runs of blocks of an earlier start (`runs`) with a few requests at a time, as far as
  // the cache has room; a run that cannot be read is left to the engine.
  const prefetch = async (runs) => {
    let next = 0;
    const worker = async () => {
      while (next < runs.length && stats.cached < CACHE * 0.75) {
        const [file, first, count] = runs[next++];
        const node = nodes[file];
        const want = node ? Math.min(node.size, (first + count) * BLOCK) - first * BLOCK : 0;
        if (want <= 0) continue;
        try {
          store(node, first, first + count - 1, await node.lazy.readAsync(first * BLOCK, first * BLOCK + want));
        } catch {
          return;
        }
      }
    };
    await Promise.all([worker(), worker(), worker(), worker()]);
  };
  return {
    stats,
    prefetch,
    // What the start read, to give to `prefetch` the next time; it stops the record.
    endTrace() {
      const done = trace;
      trace = null;
      seen.clear();
      return done;
    },
    mount() {
      const root = make(null, '/', 0o40555);
      const dirs = new Map([['', root]]);
      const dirOf = (path) => {
        if (!dirs.has(path)) {
          const cut = path.lastIndexOf('/');
          dirs.set(path, make(dirOf(path.slice(0, Math.max(cut, 0))), path.slice(cut + 1), 0o40555));
        }
        return dirs.get(path);
      };
      files.forEach((f, index) => {
        const cut = f.path.lastIndexOf('/');
        f.index = index;
        nodes[index] = make(dirOf(cut < 0 ? '' : f.path.slice(0, cut)), f.path.slice(cut + 1), 0o100444, f);
      });
      return root;
    },
  };
}

// What a start of these `files` read, kept in the page's storage so that the next start can read it
// in advance, a few requests at a time, while the loading screen moves: the engine's own reads are
// synchronous, and the page cannot answer meanwhile.
const startKey = (files) => `rustyzoo.start.${files.length}.${files.reduce((n, f) => n + f.size, 0)}`;
function readStart(files) {
  try {
    const runs = JSON.parse(localStorage.getItem(startKey(files)));
    return Array.isArray(runs) ? runs : null;
  } catch {
    return null;
  }
}
// Adds block `b` of file number `file` to `runs`, joined to the run before when it follows it; a block
// of `seen` is there already, so a block read twice counts once.
function addBlock(runs, seen, file, b) {
  if (seen.has(`${file}:${b}`)) return;
  seen.add(`${file}:${b}`);
  const last = runs[runs.length - 1];
  if (last && last[0] === file && last[1] + last[2] === b) last[2]++;
  else runs.push([file, b, 1]);
}
// Keeps what a start read, with the blocks of the record before it: what a start reads depends on
// what the settings that the start before wrote say (reached or not by this start, by timing), so a
// record that forgot a path would change from one start to the next.
function keepStart(files, runs) {
  try {
    const seen = new Set(runs.flatMap(([file, first, n]) => Array.from({ length: n }, (_, i) => `${file}:${first + i}`)));
    for (const run of readStart(files) ?? []) {
      const [file, first, n] = Array.isArray(run) ? run : [];
      if (![file, first, n].every(Number.isInteger) || !files[file]) continue; // not a record of these files
      for (let b = Math.max(first, 0); b < Math.min(first + n, Math.ceil(files[file].size / BLOCK)); b++) addBlock(runs, seen, file, b);
    }
    localStorage.setItem(startKey(files), JSON.stringify(runs));
  } catch {}
}
