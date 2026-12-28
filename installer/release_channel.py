"""Verify the public Sentinel stable channel; never extract or run release files."""
import argparse
import hashlib
from http.client import IncompleteRead
import io
import json
from pathlib import Path
import re
import subprocess
import tempfile
import time
from urllib.error import URLError
from urllib.request import HTTPRedirectHandler, Request, build_opener
import zipfile


REPO = "mathmart-AI/Sentinel"
REPO_ID = 1309076352
API = f"https://api.github.com/repositories/{REPO_ID}"
CDN = f"https://release-assets.githubusercontent.com/github-production-release-asset/{REPO_ID}/"
TAG = re.compile(r"v(?:0|[1-9][0-9]{0,9})(?:\.(?:0|[1-9][0-9]{0,9})){2}")


class ReleaseError(ValueError):
    """The published artifacts do not meet the client or distribution contract."""


def require(condition, message):
    if not condition:
        raise ReleaseError(message)


def version(tag):
    require(isinstance(tag, str) and TAG.fullmatch(tag), "Tag stable non canonique.")
    parts = tuple(map(int, tag[1:].split(".")))
    require(max(parts) <= 0xFFFFFFFF, "Composante de version hors limites.")
    return parts


class AssetRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        require(code == 302 and req.full_url.startswith(f"{API}/releases/assets/")
                and newurl.startswith(CDN) and "\\" not in newurl,
                "Redirection GitHub inattendue.")
        # Deliberately do not forward headers or accept another redirect.
        return Request(newurl)


def fetch(path, limit, *, accept="application/vnd.github+json"):
    headers = {"Accept": accept, "User-Agent": "Sentinel-release-check"}
    request = Request(API + path, headers=headers)
    with build_opener(AssetRedirect).open(request, timeout=30) as response:
        require(response.status == 200, "Réponse GitHub inattendue.")
        data = response.read(limit + 1)
    require(len(data) <= limit, "Limite de téléchargement dépassée.")
    return data


def filenames(tag):
    version(tag)
    number = tag[1:]
    return f"Sentinel-Setup-{number}-x64.exe", f"Sentinel-{number}-Windows-x64.zip"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def validate_assets(doc, expected):
    tag = doc["tag_name"]
    setup, archive = filenames(tag)
    require(doc["draft"] is False and doc["prerelease"] is False, "Release non stable.")
    require(not expected or expected == tag, "Le tag publié n’est pas encore la dernière stable.")
    files = {}
    for name, low, high in ((setup, 100_000, 100_000_000), (archive, 100_000, 120_000_000),
                            ("SHA256SUMS.txt", 1, 4096)):
        matches = [a for a in doc["assets"] if a["name"] == name]
        require(len(matches) == 1, f"Fichier absent ou en double : {name}")
        asset = matches[0]
        ident, size = asset["id"], asset["size"]
        require(type(ident) is int and 0 < ident <= 2**64 - 1
                and type(size) is int and low <= size <= high
                and asset["state"] == "uploaded"
                and asset["url"] == f"https://api.github.com/repos/{REPO}/releases/assets/{ident}"
                and asset["browser_download_url"] == f"https://github.com/{REPO}/releases/download/{tag}/{name}"
                and re.fullmatch(r"sha256:[a-f0-9]{64}", asset["digest"] or ""),
                f"Métadonnées inattendues : {name}")
        files[name] = asset
    require(len({a["id"] for a in files.values()}) == 3, "Identifiants de fichiers dupliqués.")
    return files


def verify_files(tag, data):
    setup, archive = filenames(tag)
    setup_line = f"{sha(data[setup])}  {setup}\n".encode("ascii")
    sums = setup_line + f"{sha(data[archive])}  {archive}\n".encode("ascii")
    require(data["SHA256SUMS.txt"] == sums, "Empreintes publiques différentes.")
    with zipfile.ZipFile(io.BytesIO(data[archive])) as bundle:
        expected = {setup, "Licences.txt", "Lisez-moi.txt", "SHA256SUMS.txt"}
        require(len(bundle.infolist()) == len(expected) and set(bundle.namelist()) == expected,
                "Contenu du ZIP inattendu.")
        for item in bundle.infolist():
            limit = len(data[setup]) if item.filename == setup else 10_000_000
            require(0 < item.file_size <= limit and item.compress_type in (0, 8)
                    and not item.flag_bits & 1, "Entrée du ZIP non conforme.")
        require(bundle.read(setup) == data[setup] and bundle.read("SHA256SUMS.txt") == setup_line
                and bundle.testzip() is None, "Le ZIP ne contient pas le même Setup vérifié.")


def download(tag, files):
    data = {}
    for name, asset in files.items():
        raw = fetch(f"/releases/assets/{asset['id']}", asset["size"], accept="application/octet-stream")
        require(len(raw) == asset["size"] and "sha256:" + sha(raw) == asset["digest"],
                f"Taille ou empreinte différente : {name}")
        data[name] = raw
    verify_files(tag, data)
    return data


def verify_provenance(tag, data):
    # Resolve annotated and lightweight tags to the commit, never to the tip of a branch.
    # Avoid the full diff: large source changes can interrupt a chunked
    # response even when the release and both installers are intact.
    raw = fetch(f"/commits/{tag}", 41, accept="application/vnd.github.sha")
    require(re.fullmatch(rb"[a-f0-9]{40}\n?", raw), "Commit de la release absent.")
    commit = raw.decode("ascii").rstrip("\n")
    with tempfile.TemporaryDirectory() as work:
        for name in filenames(tag):
            path = Path(work) / name
            path.write_bytes(data[name])
            subprocess.run([
                "gh", "attestation", "verify", str(path), "--repo", REPO,
                "--signer-workflow", f"{REPO}/.github/workflows/validation-windows.yml",
                "--source-digest", commit, "--source-ref", "refs/heads/main",
                "--deny-self-hosted-runners",
            ], check=True, timeout=90)
    print(f"Provenance du Setup et du ZIP confirmée : {commit}")


def verify_latest(expected):
    doc = json.loads(fetch("/releases/latest", 1_000_000))
    files = validate_assets(doc, expected)
    tag = doc["tag_name"]
    verify_provenance(tag, download(tag, files))
    print(f"{tag} : canal stable, Setup, ZIP et sommes SHA-256 conformes.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected-tag", default="")
    parser.add_argument("--attempts", type=int, choices=range(1, 5), default=1)
    args = parser.parse_args()
    if args.expected_tag:
        version(args.expected_tag)
    for attempt in range(1, args.attempts + 1):
        try:
            verify_latest(args.expected_tag)
            return
        except (URLError, TimeoutError, ConnectionError, IncompleteRead, json.JSONDecodeError,
                UnicodeDecodeError, ReleaseError, subprocess.CalledProcessError) as error:
            if attempt == args.attempts:
                raise
            print(f"{error} Nouvelle vérification dans 15 secondes.", flush=True)
            time.sleep(15)


if __name__ == "__main__":
    main()
