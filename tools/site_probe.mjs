// Public, unauthenticated end-to-end verification, with bounded CDN propagation retries.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";
import worker from "../site/sentinel-sw.js";

const expected = process.argv[2] ? readFileSync(join(process.argv[2], "site.json"), "utf8") : null;
for (let attempt = 0; ; ++attempt) {
  try {
    const raw = await worker.download(worker.INDEX + "?generation=" + Date.now(), 16000);
    const envelope = new TextDecoder().decode(raw);
    if (expected) assert.ok(envelope === expected, "Publication non propagée");
    const cache = new Map();
    const m = await worker.install({
      async match(key) { return cache.get(key)?.clone(); },
      async put(key, response) { cache.set(key, response); },
      async keys() { return []; },
    }, envelope);
    assert.equal(cache.size, worker.FILES.length + 1);
    console.log("Lot vérifié depuis GitHub :", m.tag, m.commit, worker.FILES.length, "fichiers");
    break;
  } catch (error) {
    if (attempt === 5 || !expected) throw error;
    await delay(15000);
  }
}
