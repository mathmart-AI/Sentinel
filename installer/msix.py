"""Build the French x64 Store submission, never the desktop installer."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from package import DIST, ROOT, VERSION, build_environment, cargo, notices, verify_gui

TARGET = "x86_64-pc-windows-msvc"
TEMPLATE = ROOT / "installer/store/AppxManifest.xml"
OUTPUT = DIST / "store"
BASE = f"Sentinel-Store-{VERSION}-x64"
ASSETS = {"StoreLogo": 50, "Square44x44Logo": 44, "Square150x150Logo": 150}
SCALES = (1, 2, 4)
NAMESPACE = "http://schemas.microsoft.com/appx/manifest/foundation/windows10"
UAP10 = "http://schemas.microsoft.com/appx/manifest/uap/windows10/10"


def version(value):
    if not re.fullmatch(r"[1-9]\d{0,4}(?:\.(?:0|[1-9]\d{0,4})){2}", value, re.ASCII):
        raise ValueError("Version stable majeure.mineure.correctif requise")
    if max(map(int, value.split("."))) > 65535:
        raise ValueError("Composant de version hors limites")
    return value + ".0"


def manifest():
    return TEMPLATE.read_bytes().replace(b"@VERSION@", version(VERSION).encode("ascii"))


def logos():
    for name, size in ASSETS.items():
        for scale in SCALES:
            yield f"Assets/{name}.scale-{scale * 100}.png", size * scale


def check_png(data, width, height):
    if (data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR"
            or data[16:24] != struct.pack(">II", width, height)):
        raise ValueError(f"PNG attendu : {width} x {height}")


def sdk():
    directory = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    candidates = [p / "x64" for p in directory.glob("10.0.*")
                  if re.fullmatch(r"10\.0\.\d+\.0", p.name)
                  and all((p / "x64" / tool).is_file()
                          for tool in ("makeappx.exe", "makepri.exe", "signtool.exe"))]
    if not candidates:
        raise RuntimeError("SDK Windows 10/11 x64 avec MakeAppx, MakePri et SignTool requis.")
    return max(candidates, key=lambda p: int(p.parent.name.split(".")[2]))


def verify_binary(path):
    verify_gui(path, setup=False)
    data = path.read_bytes()
    if "Sentinel - Diagnostic Windows".encode("utf-16le") not in data:
        raise ValueError("Ressource de l’édition Store absente")
    for marker in (b"api.github.com", b"winget.exe", b"sentinel-catalog", b"/SENTINELUPDATE"):
        if marker in data or marker.decode().encode("utf-16le") in data:
            raise ValueError(f"Composant externe inattendu : {marker!r}")


def build(stage, output, target):
    records = cargo("build", "--release", "--locked", "--target", target, "--features", "store",
                    "--bin", "Sentinel", "--message-format=json-render-diagnostics",
                    env=build_environment(target))
    events = [json.loads(line) for line in records.splitlines()]
    binary = next(Path(e["executable"]) for e in events
                  if e.get("executable") and e["target"]["name"] == "Sentinel")
    verify_binary(binary)
    assets = next(Path(e["out_dir"]) for e in events if e.get("out_dir")
                  and (Path(e["out_dir"]) / "sentinel-300.png").is_file())
    (stage / "Assets").mkdir()
    shutil.copyfile(binary, stage / "Sentinel.exe")
    (stage / "AppxManifest.xml").write_bytes(manifest())
    notices(target, stage)
    for name, size in logos():
        data = (assets / f"sentinel-{size}.png").read_bytes()
        check_png(data, size, size)
        (stage / name).write_bytes(data)
    for size in (300, 1080):
        shutil.copyfile(assets / f"sentinel-{size}.png", output / f"Logo-{size}.png")

def validate_package(path, stage):
    expected = {"Sentinel.exe", "Licences.txt", "resources.pri", "AppxManifest.xml",
                *[name for name, _ in logos()]}
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        if (len(names) != len(expected) + 2
                or set(names) != expected | {"AppxBlockMap.xml", "[Content_Types].xml"}
                or archive.testzip() is not None):
            raise ValueError(f"Contenu MSIX inattendu : {names}")
        for name in sorted(expected):
            if archive.read(name) != (stage / name).read_bytes():
                raise ValueError(f"Charge utile différente : {name}")
        doc = ET.fromstring(archive.read("AppxManifest.xml"))
        if doc.find(f"{{{NAMESPACE}}}Identity").get("Version") != version(VERSION):
            raise ValueError("Version de manifeste inattendue")
        if not archive.read("resources.pri"):
            raise ValueError("Index des ressources manquant")


def single_index(config):
    """Do not generate loose scale-specific PRIs meant for resource packs."""
    doc = ET.parse(config)
    root = doc.getroot()
    for group in root.findall("{*}packaging"):
        root.remove(group)
    doc.write(config, encoding="utf-8", xml_declaration=True)


def pack(stage, output, tools):
    # Keep the PRI configuration, verification copy and temporary signature
    # outside the package. MakeAppx semantic validation is always enabled.
    config = stage.parent / "priconfig.xml"
    subprocess.run([tools / "makepri.exe", "createconfig", "/cf", config, "/dq", "fr-FR",
                    "/o"], check=True)
    single_index(config)
    subprocess.run([tools / "makepri.exe", "new", "/pr", stage, "/cf", config,
                    "/mn", stage / "AppxManifest.xml", "/of", stage / "resources.pri",
                    "/o"], check=True)
    package = output / f"{BASE}.msix"
    subprocess.run([tools / "makeappx.exe", "pack", "/d", stage, "/p", package,
                    "/h", "SHA256", "/o"], check=True)
    validate_package(package, stage)
    upload = package.with_suffix(".msixupload")
    with zipfile.ZipFile(upload, "w") as archive:
        archive.write(package, package.name)
    with zipfile.ZipFile(upload) as archive:
        if archive.namelist() != [package.name] or archive.read(package.name) != package.read_bytes():
            raise ValueError("Enveloppe de soumission différente du MSIX")
    return package, upload


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-layout", action="store_true",
                        help="Valider compilation, ressources et licences, sans produire de paquet")
    args = parser.parse_args()
    windows = os.name == "nt"
    if not windows and not args.check_layout:
        parser.error("Le SDK Windows est requis pour créer la soumission.")
    with tempfile.TemporaryDirectory(prefix="sentinel-store-") as workdir:
        work = Path(workdir)
        stage, output = work / "App", work / "Output"
        stage.mkdir()
        output.mkdir()
        build(stage, output, TARGET if windows else "x86_64-pc-windows-gnu")
        if args.check_layout:
            print("Disposition MSIX vérifiée (sans MakeAppx).")
            return
        package, upload = pack(stage, output, sdk())
        hashes = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                         for p in (package, upload))
        (output / "SHA256SUMS.txt").write_text(hashes, encoding="ascii", newline="\n")
        OUTPUT.mkdir(parents=True, exist_ok=True)
        for file in output.iterdir():
            shutil.copyfile(file, OUTPUT / file.name)
        print(f"Soumission Microsoft Store non signée, non publiée : {OUTPUT / upload.name}")
        print(hashes)


if __name__ == "__main__":
    main()
