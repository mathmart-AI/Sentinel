import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import channel from "../site/release.js";

function fixture(version = "6.2.0") {
  return {
    tag_name: "v" + version, draft: false, prerelease: false,
    assets: [
      "Sentinel-Setup-" + version + "-x64.exe",
      "Sentinel-" + version + "-Windows-x64.zip",
      "SHA256SUMS.txt",
    ].map((name, i) => ({
      name, state: "uploaded", id: i + 1, size: [3739714, 3772947, 192][i],
      digest: "sha256:" + "f".repeat(64),
      url: "https://api.github.com/repos/mathmart-AI/Sentinel/releases/assets/" + (i + 1),
      browser_download_url: "https://github.com/mathmart-AI/Sentinel/releases/download/v" + version + "/" + name,
    })),
  };
}

test("all downloads and release notes follow the same stable version", () => {
  for (const version of ["6.2.0", "6.3.0", "6.4.0", "6.5.0", "12.11.123"]) {
    const data = fixture(version);
    const release = channel.stableRelease(data);
    assert.equal(release.version, version);
    assert.equal(release.notes, "https://github.com/mathmart-AI/Sentinel/releases/tag/v" + version);
    for (const [i, key] of ["setup", "zip", "hashes"].entries()) {
      assert.deepEqual(release[key], { href: data.assets[i].browser_download_url, size: data.assets[i].size });
    }
  }
});

test("incomplete or unexpected metadata never supplies a partial or external link", () => {
  for (const version of ["6.3.0-preview.1", "6.4.0-preview.1", "06.1.0", "1.0", "4294967296.0.0", "1.1.1\n", "../latest"]) {
    assert.equal(channel.stableRelease(fixture(version)), null, version);
  }
  for (const invalid of [null, {}, false, { ...fixture(), draft: true }, { ...fixture(), prerelease: true }]) {
    assert.equal(channel.stableRelease(invalid), null);
  }
  for (const edit of [
    assets => assets.pop(),
    assets => assets.push(assets[0]),
    assets => { assets[0].id = 2; },
    assets => { assets[2].size = 4097; },
    assets => { assets[1].size = -1; },
    assets => { assets[1].state = "open"; },
    assets => { assets[0].digest = null; },
    assets => { assets[1].url += "?other"; },
    assets => { assets[0].browser_download_url = "https://example.org/setup.exe"; },
    assets => { assets[1].browser_download_url = fixture("6.0.1").assets[1].browser_download_url; },
  ]) {
    const doc = fixture();
    edit(doc.assets);
    assert.equal(channel.stableRelease(doc), null, String(edit));
  }
});

test("the public request omits credentials and handles failed or malformed responses", async t => {
  let response = Response.json(fixture());
  t.mock.method(globalThis, "fetch", async (url, opts) => {
    assert.equal(url, "https://api.github.com/repositories/1309076352/releases/latest");
    assert.equal(opts.credentials, "omit");
    assert.equal(opts.referrerPolicy, "no-referrer");
    assert.equal(opts.redirect, "error");
    assert.ok(opts.signal instanceof AbortSignal);
    if (!response) throw new Error("offline");
    return response;
  });
  assert.equal((await channel.currentRelease()).version, "6.2.0");
  for (response of [null, new Response("503", { status: 503 }), new Response("bad json"),
    Response.json(fixture(), { headers: { "content-length": 2000000 } })]) {
    assert.equal(await channel.currentRelease(), null);
  }
});

test("an open page follows a new stable, pauses while hidden and recovers after a failed lookup", async () => {
  const elements = {}, events = {}, timers = new Map();
  const listen = (event, fn) => { events[event] = fn; };
  const document = {
    hidden: false,
    addEventListener: listen,
    getElementById: id => elements[id] ??= { addEventListener: listen },
  };
  let now = 0, calls = 0, version = "6.2.0";
  const interval = 10 * 60 * 1000;
  const settle = () => new Promise(resolve => setImmediate(resolve));
  const check = expected => {
    const release = channel.stableRelease(fixture(expected));
    assert.equal(elements.version.textContent, "Version " + expected);
    assert.equal(elements.notes.href, release.notes);
    for (const id of ["setup", "zip", "hashes"]) assert.equal(elements[id].href, release[id].href);
    assert.equal(elements.zip.hidden, false);
    assert.equal(elements["release-status"].hidden, true);
  };

  // Run the browser entry point with a synthetic clock. No live API or DOM dependency.
  runInNewContext(readFileSync(new URL("../site/release.js", import.meta.url), "utf8"), {
    document, window: { addEventListener: listen }, AbortController, Date: { now: () => now },
    setTimeout(fn, delay) { timers.set(fn, delay); return fn; },
    clearTimeout(fn) { timers.delete(fn); },
    async fetch() {
      calls++;
      return version ? Response.json(fixture(version)) : new Response(null, { status: 503 });
    },
  });
  await settle();
  check("6.2.0");
  assert.deepEqual([...timers.values()], [interval]);
  version = "6.3.0";
  now = interval - 1;
  await events.pageshow();
  assert.equal(calls, 1);
  assert.deepEqual([...timers.values()], [1]);
  now++;
  await [...timers.keys()][0]();
  check("6.3.0");
  assert.equal(calls, 2);

  version = "6.4.0";
  now += interval;
  await events.pageshow();
  check("6.4.0");
  assert.equal(calls, 3);

  document.hidden = true;
  await events.visibilitychange();
  assert.equal(timers.size, 0);
  now += interval;
  await events.pageshow();
  assert.equal(calls, 3);
  version = null;
  document.hidden = false;
  await events.visibilitychange();
  assert.equal(calls, 4);
  assert.equal(elements.zip.hidden, true);
  assert.equal(elements["release-status"].hidden, false);
  for (const id of ["setup", "zip", "hashes", "notes"]) {
    assert.equal(elements[id].href, "https://github.com/mathmart-AI/Sentinel/releases/latest");
  }
  version = "6.5.0";
  events.click();
  await settle();
  assert.equal(calls, 5);
  check("6.5.0");
});
