"""Build the public Sentinel feed. No installer is ever launched.
The online scan runs with read-only permissions, without the signing key.
"""
import argparse
import datetime as dt
import functools
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
import providers

HERE = Path(__file__).resolve().parent
LIMIT = 2 * 1024 * 1024
HOUR = 3600


class Direct(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def get(url, limit=LIMIT, repository=None, headers=None, first=True, body=None):
    """No credentials on redirects. Only GitHub's exact project CDN is eligible."""
    if urllib.parse.urlsplit(url).scheme != "https":
        raise ValueError("HTTPS required")
    request = urllib.request.Request(url, data=body,headers={"User-Agent": "Sentinel-catalog/1", **(headers or {})})
    try:
        response = urllib.request.build_opener(Direct).open(request, timeout=35)
    except urllib.error.HTTPError as error:
        redirect = error.headers.get("Location", "")
        if first and repository and error.code == 302 and redirect.startswith(
            f"https://release-assets.githubusercontent.com/github-production-release-asset/{repository}/"
        ):
            return get(redirect, limit, first=False)
        raise ValueError(f"{request.host}: HTTP {error.code}") from None
    with response:
        if response.status != 200:
            raise ValueError("Unexpected status")
        data = response.read(limit + 1)
        if not data or len(data) > limit:
            raise ValueError("Size limit")
        return data


def github(path):
    token = os.environ.get("GH_TOKEN")
    return json.loads(get("https://api.github.com" + path, headers={
        "Authorization": "Bearer " + token
    } if token else {}))


def numeric(version):
    if not re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,4}", version):
        raise ValueError("Invalid version")
    parts = [int(x) for x in version.split(".")]
    return parts + [0] * (5 - len(parts))

def github_version(rule, release):
    if release["draft"] or release["prerelease"]:
        raise ValueError("Not stable")
    fmt = rule["format"]
    if fmt == "ivcam":
        m = re.fullmatch(r"Release v([0-9.]+)", release["name"])
        if not m or not m[1].startswith(release["tag_name"].removeprefix("v") + "."):
            raise ValueError("Unexpected product or tag")
        version = m[1]
    elif fmt == "git":
        m = re.fullmatch(r"v([0-9.]+)\.windows\.([0-9]+)", release["tag_name"])
        if not m:
            raise ValueError("Unknown Git version")
        version = m[1] + ("." + m[2] if m[2] != "1" else "")
    else:
        version = release["tag_name"].removeprefix("v")
    numeric(version)
    name = rule["asset"].replace("{version}", version)
    assets = [a for a in release["assets"] if a["name"] == name]
    if len(assets) != 1 or assets[0]["state"] != "uploaded":
        raise ValueError("Missing or ambiguous installer")
    asset = assets[0]
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", asset["digest"] or ""):
        raise ValueError("No SHA-256")
    return version, {"site": "github", "repository": rule["repository"], "asset": asset["id"]}, asset


def winrar(rule, html):
    # Keep each language separate. Never derive it from the user's country.
    suffix = rule["suffix"]
    match = re.findall(r'href="/rar/winrar-x64-([0-9]{3,4})' + re.escape(suffix) + r'\.exe"', html)
    if len(set(match)) != 1:
        raise ValueError("Missing or ambiguous language")
    v = match[0]
    return v[:-2] + "." + v[-2:] + ".0", "/rar/winrar-x64-" + v + suffix + ".exe"


def application(entry):
    app = dict(entry)
    rule = app.pop("rule")
    source = rule["site"]
    asset = None
    if source == "github":
        repo = rule["repository"]
        version, loc, asset = github_version(rule, github(f"/repositories/{repo}/releases/latest"))
        url = asset["browser_download_url"]
        if not url.startswith("https://github.com/") or not url.endswith("/" + asset["name"]):
            raise ValueError("Unexpected GitHub URL")
    elif source == "rarlab":
        version, path = winrar(rule, rar_page())
        url = "https://www.rarlab.com" + path
        loc = {"site": source, "path": path}
    elif source == "nvidia":
        item, = json.loads(get("https://ota.nvidia.com/release/available?product=GFN-win&version=2.0.47.119&channel=OFFICIAL&deviceId=0"))
        version, url = item["version"], item["download_url"]
        if not re.fullmatch(r"https://ota-downloads\.nvidia\.com/ota/GeForceNOW-release_[a-zA-Z0-9]+\.exe", url):
            raise ValueError("Unexpected NVIDIA package")
        loc = {"site": source, "path": urllib.parse.urlsplit(url).path}
    else:
        raise ValueError("Unknown provider")
    numeric(version)
    if asset and (asset["size"] < 32768 or asset["size"] > 600_000_000):
        raise ValueError("Unexpected file size")
    data = get(url, asset["size"] if asset else 250_000_000, rule.get("repository"))
    digest = hashlib.sha256(data).hexdigest()
    if asset and (len(data) != asset["size"] or asset["digest"] != "sha256:" + digest):
        raise ValueError("Upstream digest mismatch")
    if len(data) < 32768 or data[:2] != b"MZ":
        raise ValueError("Not a Windows installer")
    if app["engine"] == "inno" and b"Inno Setup Setup Data" not in data:
        raise ValueError("Installer family changed")
    check_signer(data, app["signer"])
    return dict(app, version=version, location=loc, bytes=len(data), sha256=digest)


def check_signer(data, expected):
    if os.name != "nt":
        raise RuntimeError("Authenticode requires Windows")
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / "setup.exe"
        path.write_bytes(data)
        # No downloaded content, executable paths, or metadata are evaluated as code.
        result = subprocess.run(["pwsh.exe", "-NoProfile", "-NonInteractive", "-Command",
                                 "$ErrorActionPreference='Stop'; $s=Get-AuthenticodeSignature -LiteralPath 'setup.exe'; "
                                 "if ($s.Status -ne 'Valid' -or $s.SignatureType -ne 'Authenticode') { exit 1 }; "
                                 "$s.SignerCertificate.Subject"], cwd=work, capture_output=True,
                                timeout=70, check=True)
        subject = result.stdout.decode("ascii", "replace").strip()
        match = re.search(r'(?:^|,\s*)O=(?:"([^"]+)"|([^,]+))(?=,|$)', subject)
        if not match or (match[1] or match[2]) != expected:
            raise ValueError("Unexpected signing organisation")


@functools.cache
def rar_page():
    return get("https://www.rarlab.com/download.htm").decode("utf-8", "replace")


def driver_hosts(family):
    if family in ("wifi", "wifi6"):
        return "downloadmirror.intel.com"
    if family in ("gpu", "audio", "vad"):
        return "us.download.nvidia.com"
    if family in ("bluetooth", "ethernet", "mei"):
        return "catalog.s.download.windowsupdate.com"
    raise ValueError("Unrecognised device family")


def parse_inf(content):
    text = content.decode("utf-16") if content[:2] == b"\xff\xfe" else content.decode("ascii", "replace")
    matches = re.findall(r"^\s*DriverVer\s*=\s*(\d+/\d+/\d+)\s*,\s*([\d.]+)\s*(?:;.*)?$", text, re.I | re.M)
    if len(matches) != 1 or not re.search(r"^CatalogFile\s*=", text, re.M | re.I):
        raise ValueError("Incomplete INF")
    date, version = matches[0]
    models = sorted(set(re.findall(
        r"(?im)^[^;\r\n]*?,[ \t]*(PCI\\VEN_8086&DEV_[0-9A-F]{4}&SUBSYS_[0-9A-F]{8})[ \t]*(?=[;\r\n]|$)",
        text.upper()
    )))
    if not 1 <= len(models) <= 4096 or len(version.split(".")) != 4:
        raise ValueError("Unexpected model list or version")
    return dt.datetime.strptime(date, "%m/%d/%Y").strftime("%d/%m/%Y"), version, models


def wifi_offer(info):
    paths = set(re.findall(
        r'https://downloadmirror\.intel\.com(/[0-9]+/WiFi-[0-9.]+-Driver64-Win10-Win11\.zip)', info
    ))
    digests = set(re.findall(r"SHA512:\s*</span>\s*([0-9a-fA-F]{128})", info))
    if len(paths) != 1 or len(digests) != 1:
        raise ValueError("Unexpected Intel page")
    return paths.pop(), digests.pop().lower()


def wifi(baseline):
    # Use the platform curl client for Intel's public download page. No
    # redirects, no page-provided commands, and never relax TLS validation.
    page = "https://www.intel.com/content/www/us/en/download/18231/intel-proset-wireless-software-and-wi-fi-drivers-for-it-administrators.html"
    html = subprocess.check_output(["curl.exe" if os.name=="nt" else "curl", "-q", "-fsS",
                                   "--proto", "=https", "--max-filesize", str(LIMIT),
                                   "--max-time", "35", page], timeout=40)
    path, digest = wifi_offer(html.decode("utf-8", "replace"))
    data = get("https://downloadmirror.intel.com" + path, 180_000_000)
    if hashlib.sha512(data).hexdigest() != digest:
        raise ValueError("Intel SHA-512 mismatch")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        updates = []
        for record in baseline:
            name = {"wifi": "Netwtw08.INF", "wifi6": "Netwtw6e.INF"}[record["family"]]
            if archive.namelist().count(name) != 1 or archive.getinfo(name).file_size > 8_000_000:
                raise ValueError("Unexpected Wi-Fi driver archive")
            date, version, models = parse_inf(archive.read(name))
            if os.name == "nt":
                with tempfile.TemporaryDirectory() as work:
                    catalog = name[:-3].lower() + "cat"
                    entry, = [i for i in archive.infolist() if i.filename.lower() == catalog]
                    if entry.file_size > 8_000_000:
                        raise ValueError("Unexpected catalog size")
                    (Path(work) / name).write_bytes(archive.read(name))
                    (Path(work) / catalog).write_bytes(archive.read(entry))
                    subprocess.run(["pwsh.exe", "-NoProfile", "-NonInteractive", "-Command",
                                    "$ErrorActionPreference='Stop'; $c=Get-AuthenticodeSignature -LiteralPath '"+catalog+"'; "
                                    "if ($c.Status -ne 'Valid' -or $c.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation,') { exit 1 }"],
                                   cwd=work, timeout=70, check=True)
            if numeric(version) < numeric(record["version"]):
                raise ValueError("Older than the reviewed version")
            updates.append(dict(record, date=date, version=version, models=models, path=path,
                                sha256=hashlib.sha256(data).hexdigest(), bytes=len(data)))
        if set(updates[0]["models"]).intersection(updates[1]["models"]):
            raise ValueError("Conflicting Wi-Fi models")
        return updates


def check_pinned(record):
    url = "https://" + driver_hosts(record["family"]) + record["path"]
    request = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "Sentinel-catalog/1"})
    with urllib.request.build_opener(Direct).open(request, timeout=30) as response:
        if response.status != 200 or int(response.headers.get("Content-Length", 0)) != record["bytes"]:
            raise ValueError("Changed driver package")


def build():
    apps = []
    drivers = []
    failed = []
    def probe(label, fn):
        for attempt in range(2):
            try:
                return fn()
            except Exception as error:
                # Do not log request URLs or temporary redirect credentials.
                print(f"{label}: {type(error).__name__}", flush=True)
                if not attempt:
                    time.sleep(2)
        failed.append(label)
        return []

    for item in json.loads((HERE / "apps.json").read_text(encoding="utf-8")):
        name = f'{item["id"]} {item["language"] or item["arch"]}'
        for app in probe(name, lambda: [application(item)]):
            print(name, app["version"], app["sha256"], flush=True)
            apps.append(app)
    baseline = json.loads((HERE / "drivers.json").read_text(encoding="utf-8"))
    wireless = [r for r in baseline if r["family"] in ("wifi", "wifi6")]
    others = []
    graphics=[r for r in baseline if r["family"] in providers.NV]
    for r in baseline:
        if r["family"] in providers.MS:
            found=probe(r["family"], lambda: providers.ms_update(r,get))
            if found:
                drivers.extend(found)
            else:
                others.append(r)
    nv=probe("NVIDIA WHQL", lambda: providers.nvidia_updates(graphics,get,check_pinned,check_signer))
    if nv:
        drivers.extend(nv)
    else:
        others.extend(graphics)
    dynamic = probe("Intel Wi-Fi", lambda: wifi(wireless))
    if dynamic:
        drivers.extend(dynamic)
    else:
        others += wireless

    for path in sorted({r["path"] for r in others}):
        rows = [r for r in others if r["path"] == path]
        drivers.extend(probe(rows[0]["family"], lambda: check_pinned(rows[0]) or rows))
    for row in drivers:
        # A reviewed hardware reference can be added without shipping an EXE.
        # Wi-Fi also accepts new exact Intel subsystem IDs extracted from the INF.
        row.setdefault("models", sorted(providers.reviewed(row["family"])))
        print(row["family"], row["version"], len(row["models"]), "model IDs")
    if failed:
        print("::warning::Omitted or kept at reviewed baseline: " + ", ".join(failed))
    if not apps or not drivers:
        raise ValueError("Both categories must have a verified source")
    now = int(time.time())
    return dict(schema=1, issued=now, expires=now + 72 * HOUR, apps=apps, drivers=drivers)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if os.name != "nt":
        raise SystemExit("Full Authenticode validation requires a Windows runner.")
    result = build()
    payload = json.dumps(result, sort_keys=True, ensure_ascii=True, separators=(",", ":")).encode()
    if len(payload) + 140 > LIMIT:
        raise ValueError("Too many records")
    args.output.write_bytes(payload)
    print(f"Verified: {len(result['apps'])} apps/languages, {len(result['drivers'])} driver components")
