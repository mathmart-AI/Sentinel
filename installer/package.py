"""Build the native Windows release and its offline NSIS installer."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
NUMERIC_VERSION = VERSION.split("-", 1)[0]


def cargo(*args, env=None):
    return subprocess.check_output(["cargo", *args], cwd=ROOT, encoding="utf-8", env=env)


def build_environment(target):
    env = os.environ.copy()
    # Strip local workstation and Cargo cache paths from panic locations.
    flags = (env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f") if env.get("CARGO_ENCODED_RUSTFLAGS")
             else env.get("RUSTFLAGS", "").split())
    cache = Path(env.get("CARGO_HOME", Path.home() / ".cargo")).absolute()
    flags += [f"--remap-path-prefix={prefix}=cargo" for prefix in dict.fromkeys((cache, cache.resolve()))]
    flags.append(f"--remap-path-prefix={ROOT}=sentinel")
    if target.endswith("-msvc"):
        flags.append("-Ctarget-feature=+crt-static")
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    return env


def verify(installer, binary, seven_zip):
    with tempfile.TemporaryDirectory(prefix="sentinel-verify-") as directory:
        subprocess.run([seven_zip, "x", "-bd", f"-o{directory}", str(installer)], check=True,
                       stdout=subprocess.DEVNULL)
        for expected in [binary, DIST / "Licences.txt"]:
            extracted = Path(directory) / expected.name
            if extracted.read_bytes() != expected.read_bytes():
                raise RuntimeError(f"Fichier installé différent : {expected.name}")
    print("Vérification de l’exécutable et des notices réussie.")


def verify_gui(path, *, setup):
    """Reject an installer or app built for the wrong PE target or privilege."""
    data = path.read_bytes()
    offset, = struct.unpack_from("<I", data, 0x3c)
    if data[:2] != b"MZ" or data[offset:offset+4] != b"PE\0\0":
        raise RuntimeError(f"En-tête PE invalide : {path.name}")
    machine, = struct.unpack_from("<H", data, offset + 4)
    optional = offset + 24
    subsystem, = struct.unpack_from("<H", data, optional + 68)
    if subsystem != 2 or (not setup and machine != 0x8664):
        raise RuntimeError(f"Architecture ou sous-système invalide : {path.name}")
    level = b'requireAdministrator' if setup else b'asInvoker'
    if b'requestedExecutionLevel level="' + level + b'"' not in data:
        raise RuntimeError(f"Manifeste incorrect : {path.name}")
    identity = f'<assemblyIdentity name="Sentinel.Maintenance" version="{NUMERIC_VERSION}.0"'.encode("ascii")
    if not setup and identity not in data:
        raise RuntimeError(f"Version de manifeste incorrecte : {path.name} (attendu {NUMERIC_VERSION}.0)")


def notices(target, destination=DIST):
    packages = json.loads(cargo("metadata", "--locked", "--format-version", "1",
                               "--filter-platform", target))["packages"]
    used = {tuple(line.split()[:2]) for line in cargo(
        "tree", "--locked", "--prefix", "none", "--target", target,
        "--edges", "normal", "--format", "{p}").splitlines()}
    output = [f"Sentinel Maintenance {VERSION} — bibliothèques tierces"]
    roots = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
    groups = {}
    missing = []
    for package in sorted(packages, key=lambda p: p["name"]):
        name = package["name"]
        version = package["version"]
        if not package["source"] or (name, f"v{version}") not in used:
            continue
        label = f"{name} {version} — {package['license']}"
        folder = Path(package["manifest_path"]).parent
        files = [p for p in sorted(folder.iterdir()) if p.is_file()
                 and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"))
                 and "GPL" not in p.name.upper()]
        if not files and name.startswith("iced_"):
            files = [roots["iced"] / "LICENSE"]
        # These crates only specify an SPDX identifier. Use the same license
        # text already included by another dependency in the locked graph.
        if not files and name == "clipboard-win" and package["license"] == "BSL-1.0":
            files = [roots["error-code"] / "LICENSE"]
        if not files and name in ("zune-core", "zune-jpeg") and "Apache-2.0" in package["license"]:
            label += " · Copyright (c) 2023, Zune contributors"
            files = [roots["wmi"] / "LICENSE-APACHE"]
        # The lyon crates do not ship the workspace-level notice.
        # https://github.com/nical/lyon/blob/main/LICENSE-APACHE
        if (not files and name in ("lyon_geom", "lyon_path")
                and package["license"] == "MIT OR Apache-2.0"
                and package.get("repository") == "https://github.com/nical/lyon"):
            label += " · Apache-2.0 · Copyright 2016 Nicolas Silva"
            files = [roots["wmi"] / "LICENSE-APACHE"]
        if not files:
            missing.append(label)
        for path in files:
            body = path.read_text(encoding="utf-8-sig").strip()
            groups.setdefault(body, []).append(label)
    if missing:
        raise RuntimeError(f"Vérifier les licences manquantes : {missing}")
    for body, labels in groups.items():
        output.extend(["\n" + "=" * 70, "\n".join(labels), "", body])
    (destination / "Licences.txt").write_text("\n".join(output), encoding="utf-8-sig")


def package(installer):
    """The release archive contains the exact installer exercised by CI."""
    archive = DIST / f"Sentinel-{VERSION}-Windows-x64.zip"
    setup_hash = hashlib.sha256(installer.read_bytes()).hexdigest()
    setup_line = f"{setup_hash}  {installer.name}\n"
    preview = VERSION != NUMERIC_VERSION
    source = "actions" if preview else f"releases/tag/v{VERSION}"
    guide = (
        f"Sentinel Maintenance {VERSION} · Windows 10 et 11 x64\r\n\r\n"
        f"Extrayez ce ZIP. Vérifiez le SHA-256 de {installer.name} avec SHA256SUMS.txt.\r\n"
        "Fermez Sentinel puis lancez le Setup. Il installe l’application, sans lancer de maintenance.\r\n"
        "Ouvrez Sentinel depuis Démarrer. Une autorisation Windows permet de réutiliser les droits pendant la session.\r\n"
        "Dans Mises à jour, choisissez Tout mettre à jour ou cochez les éléments puis Installer la sélection.\r\n"
        "Le catalogue signé des applications et pilotes est vérifié à l’ouverture puis toutes les 6 h. Il n’installe rien seul.\r\n"
        "Actualiser recherche les offres sur votre PC. Vérifiez la source, la version et les accords avant d’accepter.\r\n"
        "Les paquets éditeurs compatibles complètent WinGet. Les pilotes nécessitent une restauration système disponible.\r\n"
        "Une offre déjà tentée peut rester en pause jusqu’à 24 h. Cochez-la individuellement pour réessayer.\r\n"
        "Réglez les options des lots dans Profils. Après un redémarrage demandé, choisissez Vérifier maintenant sur l’accueil.\r\n"
        "Pendant une analyse : Réduire laisse Sentinel ouvert. Changez de page et cliquez sur Voir le suivi pour revenir.\r\n"
        "Benchmark : consultez le dernier bilan WinSAT sans lancer de test. Pour un essai, branchez le PC sur secteur.\r\n"
        "Enregistrez votre travail et fermez les tâches lourdes. Confirmez A, puis B après un changement volontaire.\r\n"
        "Les variations sont en points WinSAT, pas en FPS. Les écarts non comparables sont masqués.\r\n"
        "Benchmark > Séries et CSV : cochez les essais, comparez, puis vérifiez le contenu avant tout export local.\r\n"
        "Après une restauration vérifiée des réglages de A, C reste facultatif. Le journal de la 6.5 est conservé à part.\r\n"
        "Applications : inventoriez les logiciels, consultez Détails, puis vérifiez la sélection avant toute action MSI.\r\n"
        "Moniteur > Comparer : lancez A puis B sur un même parcours (1, 5 ou 15 min). Vous pouvez réduire la fenêtre.\r\n"
        "Les mesures concernent le PC entier, pas les FPS du jeu. Elles sont effacées à la fermeture de Sentinel.\r\n"
        "Moniteur > FPS : importez deux CSV bruts de PresentMon. Le collecteur n’est ni installé ni lancé.\r\n"
        "Vue d’ensemble > Températures et applications : le direct ne conserve pas les mesures.\r\n"
        "Activer le suivi 7 j : historique local facultatif, même fenêtre réduite. Fermer Sentinel arrête le suivi.\r\n"
        "Historique > Chronologie locale : consultez une période et prévisualisez les compteurs avant tout export.\r\n"
        "Profils > Centre de restauration : vérifiez la sauvegarde du compte avant de confirmer un rétablissement.\r\n"
        "Diagnostics : mesurez le trafic réseau local et vérifiez le calendrier de support Windows.\r\n"
        "Profils > Pour une seule partie : choisissez la fenêtre du jeu, puis confirmez. Attendez la restauration en fin de jeu.\r\n"
        "Stockage > Sauvegardes de jeux : fermez le jeu et suspendez la synchronisation. La restauration crée un dossier à part.\r\n"
        "Entretien : comparez les caches à 7, 30 et 90 jours, sélectionnez les catégories. La suppression est définitive.\r\n"
        "Stockage : choisissez un disque ou un dossier local puis Analyser. Les doublons sont recherchés sur demande.\r\n"
        "Stockage > Jeux : analysez le dossier de votre bibliothèque pour voir les tailles et la place sur les autres disques.\r\n"
        "Les indices de lanceur ne garantissent pas une installation. Utilisez le lanceur du jeu pour tout déplacement.\r\n"
        "Démarrage > Gérables : désactivez ou restaurez les applications compatibles de votre compte après confirmation.\r\n"
        "Les indices à examiner ne prouvent pas une infection. Consultez Sécurité pour vérifier votre antivirus.\r\n"
        "Sentinel recherche une version stable à l’ouverture. Choisissez Mettre à jour maintenant ou Plus tard.\r\n"
        "Plus tard reporte le rappel de cette version de 24 h. Le contrôle périodique se fait toutes les 6 h.\r\n"
        "Profils > Veille et alertes : activez si souhaité l’icône près de l’horloge et l’alerte d’espace libre (5, 10 ou 15 %).\r\n"
        "La veille continue si vous réduisez Sentinel et s’arrête à la fermeture. Elle ne nettoie pas vos disques.\r\n"
        "Après une mise à jour intégrée réussie, Sentinel se rouvre. Si besoin, ouvrez-le depuis Démarrer.\r\n"
        "Vérification manuelle : Mises à jour > Vérifier la version de Sentinel.\r\n"
        "Rapports et traces : %LOCALAPPDATA%\\SentinelMaintenance.\r\n"
        "L’installateur ne possède pas de signature Authenticode. Ne désactivez aucune protection.\r\n"
        f"https://github.com/mathmart-AI/Sentinel/{source}\r\n"
    )
    if preview:
        guide = "VERSION DE TEST — remplace l’installation existante. Utilisez un PC de test.\r\n" + guide
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as bundle:
        bundle.write(installer, installer.name, compress_type=zipfile.ZIP_STORED)
        bundle.write(DIST / "Licences.txt", "Licences.txt")
        bundle.writestr("SHA256SUMS.txt", setup_line)
        bundle.writestr("Lisez-moi.txt", guide.encode("utf-8-sig"))
    with zipfile.ZipFile(archive) as bundle:
        if bundle.testzip() or hashlib.sha256(bundle.read(installer.name)).hexdigest() != setup_hash:
            raise RuntimeError("Archive non conforme à l’installateur")
    sums = setup_line + f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n"
    (DIST / "SHA256SUMS.txt").write_text(sums, encoding="ascii", newline="\n")
    print(f"SHA-256\n{sums}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=["x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu"],
                        default="x86_64-pc-windows-msvc" if os.name == "nt" else "x86_64-pc-windows-gnu")
    parser.add_argument("--nsis", type=Path, default=shutil.which("makensis") or
                        Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)")) / "NSIS/makensis.exe")
    parser.add_argument("--verify", action="store_true", help="Extraire et comparer le contenu avec 7-Zip")
    args = parser.parse_args()
    if not args.nsis.is_file():
        parser.error("Indiquez le compilateur NSIS avec --nsis.")
    seven_zip = shutil.which("7z") or shutil.which("7zz")
    if args.verify and not seven_zip:
        parser.error("7-Zip est nécessaire pour --verify.")
    DIST.mkdir(exist_ok=True)
    records = cargo("build", "--release", "--locked", "--target", args.target,
                    "--bin", "Sentinel", "--message-format=json-render-diagnostics",
                    env=build_environment(args.target))
    events = [json.loads(line) for line in records.splitlines()]
    binary = next(Path(e["executable"]) for e in events if e.get("executable") and e["target"]["name"] == "Sentinel")
    verify_gui(binary, setup=False)
    icon = next(p for e in events if e.get("out_dir") and (p := Path(e["out_dir"]) / "sentinel.ico").is_file())
    notices(args.target)
    prefix = "/" if os.name == "nt" else "-"
    definitions = {"DIST": DIST, "BINARY": binary, "VERSION": VERSION,
                   "NUMERIC_VERSION": NUMERIC_VERSION, "APPICON": icon}
    subprocess.run([str(args.nsis.resolve()), prefix + "V3", prefix + "WX", prefix + "INPUTCHARSET", "UTF8",
                    *[f"{prefix}D{k}={v}" for k, v in definitions.items()],
                    str(ROOT / "installer/Sentinel.nsi")], cwd=ROOT, check=True)
    installer = DIST / f"Sentinel-Setup-{VERSION}-x64.exe"
    verify_gui(installer, setup=True)
    if args.verify:
        verify(installer, binary, seven_zip)
    package(installer)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as e:
        sys.exit(e.returncode)
