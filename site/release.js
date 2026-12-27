"use strict";

// Keep the browser's contract aligned with installer/release_channel.py.
// GitHub supplies metadata, never markup or arbitrary navigation targets.
const repository = "mathmart-AI/Sentinel";
const releases = "https://github.com/" + repository + "/releases";
const endpoint = "https://api.github.com/repositories/1309076352/releases/latest";

function stableRelease(data) {
  const tag = data?.tag_name;
  if (typeof tag !== "string" || !/^v(?:0|[1-9]\d{0,9})(?:\.(?:0|[1-9]\d{0,9})){2}$/.test(tag) ||
      tag.slice(1).split(".").some(part => Number(part) > 0xffffffff) ||
      data.draft !== false || data.prerelease !== false || !Array.isArray(data.assets)) return null;

  const version = tag.slice(1);
  const items = [
    ["setup", "Sentinel-Setup-" + version + "-x64.exe", 100000, 100000000],
    ["zip", "Sentinel-" + version + "-Windows-x64.zip", 100000, 120000000],
    ["hashes", "SHA256SUMS.txt", 1, 4096],
  ];
  const result = { version, notes: releases + "/tag/" + tag };
  const ids = new Set();
  for (const [key, name, min, max] of items) {
    const matches = data.assets.filter(asset => asset?.name === name);
    if (matches.length !== 1) return null;
    const { id, size, state, digest, url, browser_download_url } = matches[0];
    const href = releases + "/download/" + tag + "/" + name;
    if (state !== "uploaded" || !Number.isSafeInteger(id) || id <= 0 || ids.has(id) ||
        !Number.isSafeInteger(size) || size < min || size > max ||
        typeof digest !== "string" || !/^sha256:[a-f0-9]{64}$/.test(digest) ||
        url !== "https://api.github.com/repos/" + repository + "/releases/assets/" + id ||
        browser_download_url !== href) return null;
    ids.add(id);
    result[key] = { href, size };
  }
  return result;
}

async function currentRelease() {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 6500);
  try {
    const response = await fetch(endpoint, {
      credentials: "omit", referrerPolicy: "no-referrer", redirect: "error", signal: controller.signal,
    });
    if (!response.ok || Number(response.headers.get("content-length")) > 1000000) return null;
    const body = await response.text();
    return body.length <= 1000000 ? stableRelease(JSON.parse(body)) : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timeout);
  }
}

function showRelease(release) {
  const byId = id => document.getElementById(id);
  const size = asset => (asset.size / 1000000).toLocaleString("fr-FR", {
    minimumFractionDigits: 1, maximumFractionDigits: 1,
  }) + " Mo";
  const fallback = releases + "/latest";
  byId("version").textContent = release ? "Version " + release.version : "Versions sur GitHub";
  byId("notes").href = release?.notes ?? fallback;
  byId("setup").href = release?.setup.href ?? fallback;
  byId("setup-label").textContent = release ? "Télécharger le Setup" : "Télécharger sur GitHub";
  byId("setup-size").textContent = release ? ".exe · " + size(release.setup) : "";
  byId("zip").href = release?.zip.href ?? fallback;
  byId("zip").hidden = !release;
  byId("zip-size").textContent = release ? size(release.zip) : "";
  byId("hashes").href = release?.hashes.href ?? fallback;
  byId("hashes-label").textContent = release ? "Empreintes SHA-256" : "Fichiers et empreintes sur GitHub";
  byId("release-status").hidden = Boolean(release);
}

// The page can stay open or come back from the back/forward cache. Only
// look up the public version while visible and never overlap requests.
function followStable() {
  let timer;
  let checking = false;
  let next = 0;
  async function check() {
    clearTimeout(timer);
    if (document.hidden || checking) return;
    if (Date.now() >= next) {
      checking = true;
      const release = await currentRelease();
      showRelease(release);
      checking = false;
      next = Date.now() + 10 * 60 * 1000;
    }
    if (!document.hidden) timer = setTimeout(check, Math.max(0, next - Date.now()));
  }
  document.addEventListener("visibilitychange", check);
  window.addEventListener("pageshow", check);
  document.getElementById("retry").addEventListener("click", () => {
    next = 0;
    check();
  });
  check();
}

if (typeof module !== "undefined") module.exports = { stableRelease, currentRelease, endpoint };
else followStable();
