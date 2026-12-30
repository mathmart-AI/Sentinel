"""Build the static site from the public policy and an explicit file list. No FTP."""
import argparse
from hashlib import sha256
import html
from pathlib import Path
import re
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
SITE = ROOT / "site"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
LATEST = "https://github.com/mathmart-AI/Sentinel/releases/latest"
STORE = "https://apps.microsoft.com/detail/9ndd7xbrxpg6"
CHANNEL = "https://api.github.com/repositories/1309076352/releases/latest"
SCREENS = ("moniteur", "bilan", "disque", "mises-a-jour", "profils")


def privacy(markdown, english):
    """Only the small, escaped Markdown subset used by PRIVACY.md."""
    link = ('<a lang="fr" hreflang="fr" href="../">Français</a>' if english else
            '<a lang="en" hreflang="en" href="en/">English</a>')
    lines = ['<article class="article">', f'<p class="language">{link}</p>']
    for block in markdown.strip().split("\n\n"):
        tag = "h1" if block.startswith("# ") else "h2" if block.startswith("## ") else "p"
        text = html.escape(block.removeprefix("# ").removeprefix("## "))
        text = re.sub(r"\[([^]\n]+)\]\(((?:https://|mailto:)[^\s)]+)\)", r'<a href="\2">\1</a>', text)
        text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
        text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)
        lines.append(f"<{tag}>{text}</{tag}>")
    return "\n".join([*lines, "</article>"])


def render(screens=None):
    if not re.fullmatch(r"\d+\.\d+\.\d+", VERSION):
        raise ValueError("A stable release is required")
    base = (SITE / "page.html").read_text(encoding="utf-8")
    home = (SITE / "home.html").read_text(encoding="utf-8")
    support = (SITE / "support.html").read_text(encoding="utf-8")
    fr, en = (ROOT / "PRIVACY.md").read_text(encoding="utf-8").split("\n# Sentinel privacy notice\n")
    files = {f"sentinel/{name}": (SITE / name).read_bytes()
             for name in ("style.css", "site.js", "release.js")}
    files["sentinel/media/sentinel.svg"] = (ROOT / "assets/sentinel.svg").read_bytes()
    for screen in SCREENS:
        for suffix in ("", "-dark"):
            name = f"media/{screen}{suffix}.png"
            files[f"sentinel/{name}"] = ((SITE / name).read_bytes() if screens is None else screens[name])
    # One cache key for the white-listed assets, including light/dark pairs.
    revision = sha256(b"".join(files.values())).hexdigest()[:12]
    # Only the local, root-scoped bootstrap can change the pinned key or scripts.
    # Keep it out of the signed channel and of the subdirectory-only archive.
    files["sentinel-sw.js"] = (SITE / "sentinel-sw.js").read_bytes()

    def page(path, title, description, body, *, english=False, alias=False):
        root = "sentinel/" if alias else "../" * path.count("/") or "./"
        context = {
            "BODY": body, "ROOT": root, "PATH": path, "REV": revision,
            "CONNECT": f"connect-src {CHANNEL};" if not path else "",
            "LATEST": LATEST, "STORE": STORE,
            "TITLE": html.escape(title), "DESCRIPTION": html.escape(description),
            "LANG": "en" if english else "fr",
            "SKIP": "Skip to content" if english else "Aller au contenu",
            "FOOTER": "Footer" if english else "Pied de page",
            "SECURITY": "Security" if english else "Sécurité",
            "TOUR": "Explore" if english else "Découvrir",
            "PRIVACY": "Privacy" if english else "Confidentialité",
            "THEME": "Theme" if english else "Thème",
            "SYSTEM": "System" if english else "Système",
            "LIGHT": "Light" if english else "Clair",
            "DARK": "Dark" if english else "Sombre",
        }
        page_html = base
        for key, value in context.items():
            page_html = page_html.replace(f"@@{key}@@", value)
        if "@@" in page_html:
            raise ValueError("Unknown placeholder")
        # A separate HTML fingerprint also catches text-only releases.
        page_html = page_html.replace('data-page=""', 'data-page="' +
                                      sha256(page_html.encode()).hexdigest()[:16] + '"')
        target = "index.html" if alias else f"sentinel/{path}index.html"
        files[target] = page_html.encode("utf-8")

    for alias in (False, True):
        page("", "Sentinel · Maintenance Windows",
             "Bilan, stockage, mises à jour et profils sur Windows 10 et 11 x64. Téléchargez Sentinel en français.",
             home, alias=alias)
    page("support/", "Support de Sentinel",
         "Installer Sentinel, comprendre les résultats et contacter l’assistance.", support)
    page("privacy/", "Confidentialité de Sentinel",
         "Données locales, connexions et confidentialité de Sentinel pour Windows.", privacy(fr, False))
    page("privacy/en/", "Sentinel privacy notice",
         "Local data, connections and privacy in Sentinel for Windows.",
         privacy("# Sentinel privacy notice\n" + en, True), english=True)
    return files


def build(dist, *, bootstrap=False):
    """The root page and worker need explicit opt-in for the mathmart.ch bootstrap."""
    archive = dist / ("Sentinel-mathmart.ch-amorce-v1.zip" if bootstrap else f"Sentinel-site-{VERSION}.zip")
    files = render()
    dist.mkdir(parents=True, exist_ok=True)
    with ZipFile(archive, "w") as package:
        for name, content in sorted(files.items()):
            target = dist / "site" / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
            if bootstrap or name.startswith("sentinel/"):
                package.writestr(ZipInfo(name), content, compress_type=ZIP_DEFLATED)
    return archive


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--bootstrap", action="store_true", help="Include the root page and worker for mathmart.ch")
    print(build(ROOT / "dist", bootstrap=cli.parse_args().bootstrap))
