import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash, generateKeyPairSync } from "node:crypto";
import { seal } from "./site_sign.mjs";
import worker from "../site/sentinel-sw.js";

const { privateKey, publicKey } = generateKeyPairSync("ec", { namedCurve: "prime256v1" });
const key = publicKey.export({ type: "spki", format: "der" }).toString("base64");
const origin = "https://mathmart.ch";
const name = "sentinel/support/index.html";
const digest = data => createHash("sha256").update(data).digest("hex");

class Cache {
  store = new Map();
  async put(k, r) { this.store.set(k, r); }
  async match(k) { return this.store.get(k)?.clone(); }
  async keys() { return [...this.store.keys()].map(k => new Request(origin + k)); }
  async delete(request) { return this.store.delete(new URL(request.url).pathname); }
}

async function revision(generation, mutate = () => {}) {
  const data = Object.fromEntries(worker.FILES.map(path => [path,
    Buffer.from(path.endsWith(".html") ? path + generation : path)]));
  const m = {
    channel: "mathmart.ch/sentinel/v1", tag: "v6.3.0", generation,
    source: "a".repeat(40), commit: String(generation).repeat(40),
    files: Object.fromEntries(Object.entries(data).map(([k, v]) =>
      [k, { size: v.length, sha256: digest(v) }])),
  };
  mutate(m);
  const envelope = await seal(Buffer.from(JSON.stringify(m)), privateKey, key);
  const reads = [];
  const read = async (url, max) => {
    const prefix = worker.RAW + m.commit + "/";
    assert.ok(url.startsWith(prefix));
    const file = url.slice(prefix.length);
    assert.equal(max, data[file].length);
    reads.push(file);
    return data[file];
  };
  return { m, envelope, read, reads, data };
}

test("only exact same-origin pages and assets, never scripts or unrelated sections", () => {
  const route = s => worker.route(new URL(s, origin), origin);
  assert.equal(route("/"), "index.html");
  assert.equal(route("/sentinel/support/?x=42"), name);
  assert.equal(route("/sentinel/style.css?v=abcdef"), "sentinel/style.css");
  for (const path of ["/sentinel/site.js", "/sentinel/release.js", "/sentinel-sw.js", "/cv/",
    "/sentinel/.active-v1", "/daybreak/", "/sentinel/%69ndex.html", "/sentinel", "https://other.invalid/"]) {
    assert.equal(route(path), null);
  }
  assert.equal(new Set(worker.FILES).size, 16);
});

test("reject altered payload, unknown signer, preview, path and oversized entries", async () => {
  const { envelope } = await revision(1);
  assert.equal((await worker.verify(envelope, key)).tag, "v6.3.0");
  await assert.rejects(worker.verify(envelope));
  const changed = JSON.parse(envelope);
  changed.payload = Buffer.from(Buffer.from(changed.payload, "base64").toString().replace("6.3.0", "6.4.0")).toString("base64");
  await assert.rejects(worker.verify(JSON.stringify(changed), key));
  for (const mutate of [
    m => { m.tag += "-preview.1"; }, m => { m.commit = "../foo"; },
    m => { m.channel = "other"; }, m => { m.files[name].size = 200000; },
    m => { m.files[name].sha256 = "0"; }, m => { delete m.files[name]; },
    m => { m.files["sentinel/site.js"] = m.files[name]; },
  ]) await assert.rejects(revision(1, mutate));
});

test("atomic install, deduplication, interrupted transfer, repair and rollback protection", async () => {
  const cache = new Cache();
  const a = await revision(1);
  const b = await revision(2);
  const install = (r, read = r.read) => worker.install(cache, r.envelope, read, key);
  assert.equal(await worker.active(cache, key), null);
  await install(a);
  assert.equal(a.reads.length, 16);
  await install(a);
  assert.equal(a.reads.length, 16);
  const active = async r => {
    const m = await worker.active(cache, key);
    assert.deepEqual(m, r.m);
    assert.equal(cache.store.size, 17);
    for (const path of worker.FILES) {
      assert.deepEqual(Buffer.from(await worker.validated(cache, m, path)), r.data[path]);
    }
  };
  await active(a);
  for (const failure of [() => { throw new Error("offline"); }, () => Buffer.alloc(b.data[name].length)]) {
    await assert.rejects(install(b, (url, max) => url.endsWith(name) ? failure() : b.read(url, max)));
    await active(a);
  }
  const realPut = cache.put;
  cache.put = async (k, r) => {
    if (k === worker.POINTER) throw new Error("quota");
    return realPut.call(cache, k, r);
  };
  await assert.rejects(install(b));
  await active(a);
  cache.put = realPut;
  b.reads.length = 0;
  await install(b);
  assert.deepEqual(b.reads.sort(), [...worker.PAGES].sort());
  await active(b);
  await assert.rejects(install(a));
  await assert.rejects(install(await revision(2, m => { m.commit = "d".repeat(40); })));
  await active(b);
  const id = worker.keyFor(b.m.files[name].sha256, name);
  await cache.put(id, new Response(Buffer.alloc(b.data[name].length)));
  assert.equal(await worker.validated(cache, b.m, name), null);
  b.reads.length = 0;
  await install(b);
  assert.deepEqual(b.reads, [name]);
  await active(b);
  await cache.put(worker.POINTER, new Response("broken"));
  assert.equal(await worker.active(cache, key), null);
});

test("bounded downloads without credentials or referrer and local fallback if storage fails", async t => {
  const endpoint = worker.INDEX;
  const fetch = t.mock.method(globalThis, "fetch", async (url, options) => {
    assert.equal(url, endpoint);
    assert.equal(options.credentials, "omit");
    assert.equal(options.redirect, "error");
    assert.equal(options.referrerPolicy, "no-referrer");
    assert.equal(options.cache, "no-store");
    return new Response("test");
  });
  assert.equal(new TextDecoder().decode(await worker.download(endpoint, 4)), "test");
  await assert.rejects(worker.download(endpoint, 3));
  fetch.mock.mockImplementation(async () => new Response("html", { status: 404 }));
  await assert.rejects(worker.download(endpoint, 8));
  fetch.mock.mockImplementation(async () => new Response("x", { headers: { "content-length": "50000" } }));
  await assert.rejects(worker.download(endpoint, 8));
  fetch.mock.mockImplementation(async request => new Response("local " + request.url));
  const request = new Request(origin + "/" + name);
  assert.equal(await (await worker.serve(request, name)).text(), "local " + request.url);
});
