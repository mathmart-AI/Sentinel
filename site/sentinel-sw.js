/* Sentinel · mathmart.ch. Verify all content before making a revision visible.
   This worker and the two executable scripts ONLY come from Infomaniak. */
"use strict";

const PUBLIC_KEY = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAECwFYbj1jX6uZRJRz9iWPW9ovKtVX2rH7Y0QA5hHZCA+iZXxJKhAPaU6/GPwBdjB8T4JcKka2dyXYt/Esak9Jnw==";
const RAW = "https://raw.githubusercontent.com/mathmart-AI/Sentinel/";
const INDEX = RAW + "site-v1/site.json";
const PAGES = ["index.html", "sentinel/index.html", "sentinel/support/index.html",
  "sentinel/privacy/index.html", "sentinel/privacy/en/index.html"];
const FILES = [...PAGES, "sentinel/style.css",
  ...["bilan", "disque", "mises-a-jour", "moniteur", "profils"].flatMap(name =>
    ["", "-dark"].map(suffix => "sentinel/media/" + name + suffix + ".png"))];
const KIND = { html: "text/html; charset=utf-8", css: "text/css; charset=utf-8", png: "image/png" };
const LIMIT = { html: 150000, css: 100000, png: 850000 };
const STORAGE = "mathmart-sentinel-content-v1";
const POINTER = "/sentinel/.active-v1";
const REVISION = "/sentinel/.revision-v1/";
const INTERVAL = 10 * 60 * 1000;
const decoder = new TextDecoder("utf-8", { fatal: true });
const hex = raw => [...new Uint8Array(raw)].map(n => n.toString(16).padStart(2, "0")).join("");
const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
const extension = name => name.split(".").pop();
const keyFor = (id, name) => REVISION + id + "/" + name;
const sha = async value => hex(await crypto.subtle.digest("SHA-256", value));

function check(condition) {
  if (!condition) throw new Error("Contenu de la vitrine non vérifiable");
}

function route(url, origin) {
  if (url.origin !== origin || !url.pathname.startsWith("/")) return null;
  let name = url.pathname.slice(1);
  if (!name || name.endsWith("/")) name += "index.html";
  return FILES.includes(name) ? name : null;
}

async function verify(envelope, publicKey = PUBLIC_KEY) {
  const { signature, payload } = JSON.parse(envelope);
  check(typeof signature === "string" && typeof payload === "string" &&
    signature.length === 88 && payload.length <= 12000);
  const k = await crypto.subtle.importKey("spki", bytes(publicKey),
    { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]);
  const data = bytes(payload);
  check(await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, k, bytes(signature), data));
  const m = JSON.parse(decoder.decode(data));
  check(m.channel === "mathmart.ch/sentinel/v1" && /^[a-f0-9]{40}$/.test(m.commit) &&
    /^[a-f0-9]{40}$/.test(m.source) && Number.isSafeInteger(m.generation) && m.generation > 0 &&
    /^v(?:0|[1-9]\d{0,9})(?:\.(?:0|[1-9]\d{0,9})){2}$/.test(m.tag) &&
    Object.keys(m.files).length === FILES.length);
  let total = 0;
  for (const name of FILES) {
    const file = m.files[name];
    check(file && /^[a-f0-9]{64}$/.test(file.sha256) && Number.isInteger(file.size) &&
      file.size > 0 && file.size <= LIMIT[extension(name)]);
    total += file.size;
  }
  check(total <= 6000000);
  return m;
}

async function download(url, max) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 15000);
  try {
    const response = await fetch(url, { credentials: "omit", redirect: "error", cache: "no-store",
      referrerPolicy: "no-referrer", signal: controller.signal });
    check(response.status === 200 && Number(response.headers.get("content-length")) <= max);
    const reader = response.body.getReader();
    const result = new Uint8Array(max);
    let offset = 0;
    for (;;) {
      const { value, done } = await reader.read();
      if (done) return result.slice(0, offset);
      if (offset + value.length > max) {
        await reader.cancel();
        check(false);
      }
      result.set(value, offset);
      offset += value.length;
    }
  } finally { clearTimeout(timer); }
}

async function active(cache, publicKey) {
  const pointer = await cache.match(POINTER);
  if (!pointer) return null;
  try { return await verify(await pointer.text(), publicKey); } catch { return null; }
}

async function validated(cache, m, name) {
  if (!m) return null;
  const file = m.files[name];
  const cached = await cache.match(keyFor(file.sha256, name));
  if (!cached) return null;
  const data = await cached.arrayBuffer();
  if (data.byteLength !== file.size || await sha(data) !== file.sha256) return null;
  return data;
}

async function install(cache, envelope, read = download, publicKey = PUBLIC_KEY) {
  const m = await verify(envelope, publicKey);
  const old = await active(cache, publicKey);
  if (old) {
    check(m.generation > old.generation ||
      (m.generation === old.generation && m.commit === old.commit));
  }
  // All files are addressed by their digest. A failure at any point before
  // the single pointer write leaves the previous complete set active.
  async function prune(revision) {
    const keep = new Set(revision ? FILES.map(name => keyFor(revision.files[name].sha256, name)) : []);
    for (const request of await cache.keys()) {
      const key = new URL(request.url).pathname;
      if (key.startsWith(REVISION) && !keep.has(key)) await cache.delete(request);
    }
  }
  const pending = FILES.slice();
  async function stage() {
    while (pending.length) {
      const name = pending.pop();
      const file = m.files[name];
      const key = keyFor(file.sha256, name);
      if (await validated(cache, m, name)) continue;
      const data = await read(RAW + m.commit + "/" + name, file.size);
      check(data.byteLength === file.size && await sha(data) === file.sha256);
      await cache.put(key, new Response(data));
    }
  }
  const done = await Promise.allSettled(Array.from({ length: 4 }, stage));
  try {
    check(done.every(x => x.status === "fulfilled"));
    await cache.put(POINTER, new Response(envelope));
  } catch (error) {
    await prune(old).catch(() => {});
    throw error;
  }
  await prune(m).catch(() => {});
  return m;
}

let inFlight;
async function refresh() {
  const cache = await caches.open(STORAGE);
  const last = Number(await (await cache.match("/sentinel/.checked-v1"))?.text());
  const now = Date.now();
  if (now >= last && now - last < INTERVAL && await active(cache)) return;
  const envelope = decoder.decode(await download(INDEX, 16000));
  await install(cache, envelope);
  await cache.put("/sentinel/.checked-v1", new Response(String(now)));
}

async function serve(request, name) {
  try {
    const cache = await caches.open(STORAGE);
    const m = await active(cache);
    const data = await validated(cache, m, name);
    if (data) {
      const headers = {
        "Content-Type": KIND[extension(name)],
        "Cache-Control": "no-store",
        "X-Content-Type-Options": "nosniff",
        "Referrer-Policy": "no-referrer",
        "X-Sentinel-Site": m.commit,
      };
      if (PAGES.includes(name)) {
        const channel = PAGES.indexOf(name) < 2
          ? "connect-src https://api.github.com/repositories/1309076352/releases/latest; " : "";
        headers["Content-Security-Policy"] = "default-src 'none'; " + channel +
          "script-src 'self'; worker-src 'self'; img-src 'self'; style-src 'self'; " +
          "object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
      }
      return new Response(data, { headers });
    }
  } catch { /* Storage may be disabled or evicted. */ }
  return fetch(request);
}

if (typeof module !== "undefined") {
  module.exports = { PUBLIC_KEY, FILES, PAGES, INDEX, RAW, POINTER, route, verify, install,
    active, validated, download, serve, refresh, keyFor };
} else {
  self.addEventListener("activate", event => event.waitUntil(self.clients.claim()));
  self.addEventListener("fetch", event => {
    const request = event.request;
    if (request.method !== "GET" || request.headers.has("Range")) return;
    const name = route(new URL(request.url), self.location.origin);
    if (name) event.respondWith(serve(request, name));
  });
  self.addEventListener("message", event => {
    if (event.data !== "sentinel:check" || !event.source?.url) return;
    const name = route(new URL(event.source.url), self.location.origin);
    if (!PAGES.includes(name)) return;
    inFlight ??= refresh().catch(() => {}).finally(() => { inFlight = undefined; });
    event.waitUntil(inFlight.then(async () => {
      const cache = await caches.open(STORAGE);
      const m = await active(cache);
      const data = await validated(cache, m, name);
      const page = data && decoder.decode(data).match(/<html lang="(?:fr|en)" data-page="([0-9a-f]{16})">/);
      if (page) event.source.postMessage({ type: "sentinel:page", id: page[1], source: m.source });
    }).catch(() => {}));
  });
}
