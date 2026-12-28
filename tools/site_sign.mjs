// The only step with access to the site signing key. Never log key bytes.
import { createPrivateKey, sign } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import worker from "../site/sentinel-sw.js";

export async function seal(data, privateKey, publicKey = worker.PUBLIC_KEY) {
  const proof = sign("sha256", data, { key: privateKey, dsaEncoding: "ieee-p1363" });
  const result = JSON.stringify({ payload: data.toString("base64"), signature: proof.toString("base64") });
  await worker.verify(result, publicKey);
  return result;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = process.argv[2];
  const raw = readFileSync(join(dir, "manifest.json"));
  const doc = JSON.parse(raw);
  if (!process.env.SITE_SIGNING_V1 || process.env.GITHUB_REF !== "refs/heads/main" ||
      process.env.GITHUB_REPOSITORY_ID !== "1309076352" || process.env.GITHUB_SHA !== doc.source) {
    throw new Error("Contexte de signature incorrect");
  }
  const key = createPrivateKey({
    key: Buffer.from(process.env.SITE_SIGNING_V1, "base64"), type: "pkcs8", format: "der",
  });
  const result = await seal(raw, key);
  writeFileSync(join(dir, "site.json"), result, { flag: "wx" });
}
