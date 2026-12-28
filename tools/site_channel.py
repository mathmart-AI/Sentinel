"""Publish only the Sentinel static content; no executable code, FTP or release writes."""
import argparse
import base64
from datetime import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess

import site_build as site

API = "repos/mathmart-AI/Sentinel"
REF = "heads/site-v1"
SCREENS = {"bilan": "Home", "disque": "Storage", "profils": "Profiles",
           "mises-a-jour": "Updates", "moniteur": "live"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def screenshots(folder):
    images = {}
    for name, prefix in SCREENS.items():
        for suffix in ("", "-dark"):
            theme = "-light" if not suffix and name == "moniteur" else suffix
            path = folder / f"{prefix}-1150{theme}-tiny-skia.png"
            require(path.is_file() and not path.is_symlink() and 10000 < path.stat().st_size <= 850000,
                    f"Capture manquante ou taille inattendue : {name}{suffix}")
            png = path.read_bytes()
            require(png[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
                    and struct.unpack(">II", png[16:24]) == (2300, 1550)
                    and png.endswith(b"\0\0\0\0IEND\xaeB\x60\x82"), "Capture invalide")
            images[f"media/{name}{suffix}.png"] = png
    require(len(set(images.values())) == 10, "Captures incomplètes ou dupliquées")
    return images


def content(images):
    files = site.render(images)
    names = {"index.html", "sentinel/index.html", "sentinel/support/index.html",
             "sentinel/privacy/index.html", "sentinel/privacy/en/index.html",
             "sentinel/style.css", *("sentinel/" + n for n in images)}
    require(len(names) == 16 and names <= files.keys(), "Liste des pages inattendue")
    result = {name: files[name] for name in sorted(names)}
    require(sum(map(len, result.values())) <= 6_000_000, "Lot trop volumineux")
    for name, data in result.items():
        if name.endswith(".html"):
            scripts = re.findall(r"<script\b[^>]*>.*?</script>", data.decode(), flags=re.I | re.S)
            require(len(scripts) == (2 if name in ("index.html", "sentinel/index.html") else 1)
                    and all(re.fullmatch(
                        r'<script src="(?:sentinel/|(?:\.\.?/)+)(?:site|release)\.js\?v=[a-f0-9]{12}"(?: defer)?></script>',
                        script) for script in scripts), "Script inattendu")
    return result


def metadata(files, source, commit, generation):
    require(all(re.fullmatch("[0-9a-f]{40}", sha) for sha in [source, commit]), "Révision invalide")
    return {
        "channel": "mathmart.ch/sentinel/v1", "source": source, "commit": commit,
        "generation": generation, "tag": "v" + site.VERSION,
        "files": {name: {"sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}
                  for name, data in files.items()},
    }


def api(path, body=None, method="POST"):
    args = ["gh", "api", API + "/" + path]
    if body is not None:
        args += ["-X", method, "--input", "-"]
    result = subprocess.run(args, input=json.dumps(body).encode() if body is not None else None,
                            stdout=subprocess.PIPE, timeout=60, check=True)
    return json.loads(result.stdout)


def ready(source):
    """The visible release, the tested revision, and the rendered app must agree."""
    require(re.fullmatch(r"[a-f0-9]{40}", source), "Révision invalide")
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", site.VERSION):
        return False
    tag = "v" + site.VERSION
    release = api("releases/latest")
    if (api("git/ref/heads/main")["object"]["sha"] != source or release["tag_name"] != tag
            or release["draft"] or release["prerelease"]):
        return False
    runs = api("actions/workflows/ci.yml/runs?event=push&branch=main&head_sha=" + source + "&per_page=1")
    if not runs["workflow_runs"] or runs["workflow_runs"][0]["conclusion"] != "success":
        return False
    comparison = api(f"compare/{tag}...{source}")
    if comparison["status"] not in ("ahead", "identical") or len(comparison["files"]) >= 300:
        return False
    return not any(path in {"Cargo.toml", "Cargo.lock", "build.rs"} or
                   path.startswith(("src/", "assets/", ".cargo/"))
                   for change in comparison["files"]
                   for path in (change["filename"], change.get("previous_filename", "")))


def current(source, tag):
    require(api("git/ref/heads/main")["object"]["sha"] == source, "main a avancé")
    release = api("releases/latest")
    require(release["tag_name"] == tag and not release["draft"] and not release["prerelease"],
            "Version différente de la stable publiée")


def prior():
    matches = api("git/matching-refs/" + REF)
    return next((r["object"]["sha"] for r in matches if r["ref"] == "refs/" + REF), None)


def commit_files(files, parent, message):
    entries = []
    for path, data in files.items():
        blob = api("git/blobs", {"content": base64.b64encode(data).decode(), "encoding": "base64"})
        entries.append({"path": path, "mode": "100644", "type": "blob", "sha": blob["sha"]})
    tree = api("git/trees", {"tree": entries})
    return api("git/commits", {"message": message, "tree": tree["sha"],
                               "parents": [parent] if parent else []})["sha"]


def stage(screens, folder):
    source = os.environ["GITHUB_SHA"]
    require(os.environ["GITHUB_REF"] == "refs/heads/main", "Branche inattendue")
    current(source, "v" + site.VERSION)
    files = content(screenshots(screens))
    parent = prior()
    commit = commit_files(files, parent, f"Vitrine de Sentinel {site.VERSION} · {source}")
    generation = int(datetime.fromisoformat(api("git/commits/" + commit)["committer"]["date"]).timestamp())
    folder.mkdir(exist_ok=False)
    (folder / "manifest.json").write_text(json.dumps(metadata(files, source, commit, generation),
                                                    separators=(",", ":"), sort_keys=True))
    (folder / "parent").write_text(parent or "")


def publish(folder):
    data = (folder / "manifest.json").read_bytes()
    m = json.loads(data)
    parent = (folder / "parent").read_text() or None
    envelope = (folder / "site.json").read_bytes()
    require(base64.b64decode(json.loads(envelope)["payload"], validate=True) == data,
            "Le manifeste ne correspond pas au lot signé")
    require(os.environ["GITHUB_SHA"] == m["source"] and prior() == parent, "Révision dépassée")
    revision = commit_files({"site.json": envelope}, m["commit"], f"Signature de la vitrine · {m['tag']}")
    current(m["source"], m["tag"])
    if parent:
        api("git/refs/" + REF, {"sha": revision, "force": False}, "PATCH")
    else:
        api("git/refs", {"ref": "refs/" + REF, "sha": revision})
    require(prior() == revision, "Publication non confirmée")
    print(f"Vitrine vérifiée {m['tag']} · {m['commit']} · {len(m['files'])} fichiers")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("step", choices=["check", "images", "stage", "publish"])
    cli.add_argument("folder", type=Path, nargs="?")
    cli.add_argument("--screens", type=Path)
    args = cli.parse_args()
    if args.step == "check":
        ok = ready(os.environ["GITHUB_SHA"])
        print("Stable et CI confirmées." if ok else "Pas de stable correspondante validée : aucune publication.")
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            print("ready=" + str(ok).lower(), file=output)
    elif args.step == "images":
        content(screenshots(args.folder))
    elif args.step == "stage":
        stage(args.screens, args.folder)
    else:
        publish(args.folder)
