// Hub Köprüsü (Hub Bridge). Sentinel Hub'ın uygulama arayüzünü kendi penceresinde göstermesini sağlar.
//
// Uygulamanın kendi penceresi preload + IPC ile ana süreçle konuşur. Hub'ın penceresi başka bir süreç olduğu için o IPC'ye
// ulaşamaz. Bu modül şunu yapar: arayüz dosyalarını yalnızca 127.0.0.1 üzerinden sunar, preload'ın verdiği `window.api`
// nesnesini aynı adlarla yeniden kurar (çağrılar HTTP POST, ana süreçten gelen olaylar SSE ile) ve Hub'ın bulabilmesi için
// bir keşif dosyası yazar. Uygulamanın kendi kodu değişmez; yalnızca izin verilen kanallar açılır.
//
// Güvenlik: rastgele jeton URL yolunun içinde, Host başlığı 127.0.0.1 olmalı, yalnızca `handlers` listesindeki kanallar çağrılır,
// statik dosyalar yalnızca bildirilen klasörden sunulur.
//
// Bu dosyanın aynısı her Sentinel uygulamasına kopyalanır (ortak paket yok); uygulamaya özel her şey start() seçeneklerindedir.
'use strict';
const http = require('http');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg',
  '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf',
};

let server = null;
let token = '';
let port = 0;
let opts = null;
let discoveryFile = '';
const clients = new Set();

const bridgeDir = () => path.join(process.env.APPDATA || require('os').homedir(), 'SentinelHub', 'bridge');

// Sayfanın `window.api` nesnesini kuran betik. spec: { ad: ['invoke'|'send'|'on', kanal] | değer }
function shimSource(spec) {
  return `(() => {
  const base = '/' + location.pathname.split('/')[1];
  const spec = ${JSON.stringify(spec)};
  const listeners = {};
  let es = null;
  const rpc = async (channel, args) => {
    const r = await fetch(base + '/rpc', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ channel, args }) });
    const j = await r.json();
    if (!j.ok) throw new Error(j.error || 'hub-bridge');
    return j.result;
  };
  const listen = (channel, cb) => {
    (listeners[channel] = listeners[channel] || []).push(cb);
    if (!es) {
      es = new EventSource(base + '/events');
      es.onmessage = (e) => { try { const m = JSON.parse(e.data); (listeners[m.channel] || []).forEach((f) => f(...(m.args || []))); } catch {} };
    }
  };
  const api = {};
  for (const [name, def] of Object.entries(spec)) {
    if (!Array.isArray(def)) { api[name] = def; continue; }
    const [kind, channel] = def;
    if (kind === 'invoke') api[name] = (...a) => rpc(channel, a);
    else if (kind === 'send') api[name] = (...a) => { rpc(channel, a).catch(() => {}); };
    else if (kind === 'on') api[name] = (cb) => listen(channel, cb);
  }
  api.hosted = 'sentinel-hub';
  window.api = Object.freeze(api);
})();`;
}

function readBody(req, limit = 64 * 1024) {
  return new Promise((resolve, reject) => {
    let n = 0; const chunks = [];
    req.on('data', (c) => { n += c.length; if (n > limit) { reject(new Error('too big')); req.destroy(); } else chunks.push(c); });
    req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
    req.on('error', reject);
  });
}

function hostOk(req) {
  const h = String(req.headers.host || '');
  return h === `127.0.0.1:${port}` || h === `localhost:${port}`;
}

function serveFile(res, root, rel, inject) {
  const file = path.resolve(root, rel);
  if (file !== root && !file.startsWith(root + path.sep)) { res.writeHead(403); return res.end(); }
  fs.readFile(file, (err, buf) => {
    if (err) { res.writeHead(404); return res.end(); }
    const ext = path.extname(file).toLowerCase();
    if (inject && ext === '.html') {
      // Köprü betiği, sayfanın kendi betiklerinden önce yüklenmeli
      const html = buf.toString('utf8').replace(/<script\b/i, '<script src="__hub-shim.js"></script>\n  <script');
      res.writeHead(200, { 'content-type': MIME['.html'], 'cache-control': 'no-store' });
      return res.end(html);
    }
    res.writeHead(200, { 'content-type': MIME[ext] || 'application/octet-stream', 'cache-control': 'no-store' });
    res.end(buf);
  });
}

async function onRequest(req, res) {
  try {
    if (!hostOk(req)) { res.writeHead(403); return res.end(); }
    const url = new URL(req.url, 'http://127.0.0.1');
    const parts = url.pathname.split('/').filter(Boolean);
    if (parts[0] !== token) { res.writeHead(404); return res.end(); }
    const [, a, b] = parts;

    if (a === 'events' && req.method === 'GET') {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', connection: 'keep-alive' });
      res.write(': ok\n\n');
      clients.add(res);
      req.on('close', () => clients.delete(res));
      return;
    }
    if (a === 'rpc' && req.method === 'POST') {
      // Başka bir siteden gelen istekleri reddet (Origin yalnızca kendi kaynağımız olabilir)
      const origin = req.headers.origin;
      if (origin && origin !== `http://127.0.0.1:${port}` && origin !== `http://localhost:${port}`) { res.writeHead(403); return res.end(); }
      const { channel, args } = JSON.parse(await readBody(req));
      const fn = opts.handlers[channel];
      res.writeHead(200, { 'content-type': 'application/json' });
      if (typeof fn !== 'function') return res.end(JSON.stringify({ ok: false, error: 'unknown channel' }));
      try {
        const result = await fn({ sender: null, hub: true }, ...(Array.isArray(args) ? args : []));
        return res.end(JSON.stringify({ ok: true, result: result === undefined ? null : result }));
      } catch (e) {
        return res.end(JSON.stringify({ ok: false, error: String((e && e.message) || e) }));
      }
    }

    const page = opts.pages[a];
    if (page && req.method === 'GET') {
      const root = path.resolve(opts.root, page.dir);
      if (b === '__hub-shim.js') {
        res.writeHead(200, { 'content-type': MIME['.js'], 'cache-control': 'no-store' });
        return res.end(shimSource(page.api));
      }
      const rel = b ? decodeURIComponent(parts.slice(2).join('/')) : page.html;
      return serveFile(res, root, rel, rel === page.html);
    }
    res.writeHead(404); res.end();
  } catch {
    try { res.writeHead(400); res.end(); } catch {}
  }
}

/**
 * opts: { appId, title, version, root, handlers: { kanal: (event, ...args) => any },
 *         pages: { id: { title, dir, html, api: {...}, width, height } } }
 */
function start(options) {
  if (server) return Promise.resolve(info());
  opts = options;
  token = crypto.randomBytes(16).toString('hex');
  return new Promise((resolve, reject) => {
    server = http.createServer(onRequest);
    server.on('error', (e) => { server = null; reject(e); });
    server.listen(0, '127.0.0.1', () => {
      port = server.address().port;
      try {
        fs.mkdirSync(bridgeDir(), { recursive: true });
        discoveryFile = path.join(bridgeDir(), `${opts.appId}.json`);
        fs.writeFileSync(discoveryFile, JSON.stringify(info()), 'utf8');
      } catch {}
      resolve(info());
    });
  });
}

function info() {
  return {
    appId: opts.appId, title: opts.title, version: opts.version, pid: process.pid, port, token,
    pages: Object.entries(opts.pages).map(([id, p]) => ({
      id, title: p.title, url: `http://127.0.0.1:${port}/${token}/${id}/`, width: p.width || 480, height: p.height || 520,
    })),
  };
}

function stop() {
  for (const c of clients) { try { c.end(); } catch {} }
  clients.clear();
  if (server) { try { server.close(); } catch {} server = null; }
  if (discoveryFile) { try { fs.unlinkSync(discoveryFile); } catch {} discoveryFile = ''; }
}

// Ana süreçten arayüze olay (webContents.send karşılığı)
function emit(channel, ...args) {
  if (!clients.size) return;
  const line = `data: ${JSON.stringify({ channel, args })}\n\n`;
  for (const c of clients) { try { c.write(line); } catch {} }
}

const active = () => !!server;
// Hub'ın arayüze bağlı olup olmadığı (açık olay akışı var mı)
const hubConnected = () => clients.size > 0;
module.exports = { start, stop, emit, active, hubConnected, info: () => (server ? info() : null) };
