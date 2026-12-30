"""Preview the Sentinel roadmap locally. Only --apply writes to GitHub Project 2."""
import argparse
from datetime import datetime, timedelta
import json
from pathlib import Path
import re
import subprocess


ROOT = Path(__file__).resolve().parents[1]
OWNER = "mathmart-AI"
REPO = f"{OWNER}/Sentinel"
PROJECT = "2"
PROJECT_NAME = "Sentinel · Feuille de route 2027"
DATES = ("Début", "Fin prévue")
# Pin the version/issue pairs: an extra link in Markdown must never expand
# the set of issue fields that --apply is allowed to edit.
ISSUES = {
    "5.8": "1", "5.9": "2", "6.0": "3", "6.1": "4", "6.2": "5", "6.3": "6",
    "6.4": "29", "6.5": "33", "6.6": "37", "6.7": "38", "6.8": "39",
    "6.9": "40", "7.0": "35",
}
ROW = re.compile(
    r"^\| \[(\d+\.\d+ · [^\]\n]+)\]\(https://github\.com/mathmart-AI/Sentinel/issues/(\d+)\)"
    r" \| (\d{2}/\d{2}/\d{4}) \| (\d{2}/\d{2}/\d{4}) \|", re.MULTILINE
)


def plan(markdown):
    rows = {}
    for title, issue, first, last in ROW.findall(markdown):
        start, end = [datetime.strptime(s, "%d/%m/%Y").date() for s in (first, last)]
        version = title.split()[0]
        if start > end or issue in rows or ISSUES.get(version) != issue:
            raise ValueError(f"Vérifier la ligne #{issue}.")
        # Mermaid end dates are exclusive; the table and project dates are inclusive.
        key = "v" + version.replace(".", "")
        suffix = f"{key}, {start}, {end + timedelta(days=1)}"
        matches = re.findall(r":(?:(?:active|done), )?(" + key + r", [^\n]*)$", markdown, re.MULTILINE)
        if matches != [suffix]:
            raise ValueError(f"Dates du diagramme et du tableau différentes pour #{issue}.")
        rows[issue] = (title, start.isoformat(), end.isoformat())
    if set(rows) != set(ISSUES.values()):
        raise ValueError("Le calendrier doit comporter les tickets des deux cycles de Sentinel.")
    return rows


def gh(*args):
    result = subprocess.run(["gh", *args], capture_output=True, encoding="utf-8", timeout=45)
    if result.returncode:
        if "required scopes" in result.stderr or "read:project" in result.stderr:
            raise SystemExit("Accès GitHub Projects absent : lecture pour --check, écriture pour --apply.")
        raise SystemExit(f"Échec de GitHub CLI ({result.returncode}). Vérifier le projet puis relancer --check.")
    return result.stdout


def read_project():
    # Use field names from the project rather than generated JSON column keys.
    query = """
    query($owner: String!, $n: Int!) {
      user(login: $owner) {
        projectV2(number: $n) {
          title closed
          a: field(name: "Début") { ... on ProjectV2Field { dataType } }
          b: field(name: "Fin prévue") { ... on ProjectV2Field { dataType } }
          items(first: 100) {
            nodes {
              content { ... on Issue { url title } }
              start: fieldValueByName(name: "Début") { ... on ProjectV2ItemFieldDateValue { date } }
              end: fieldValueByName(name: "Fin prévue") { ... on ProjectV2ItemFieldDateValue { date } }
            }
          }
        }
      }
    }"""
    data = json.loads(gh("api", "graphql", "-f", f"query={query}",
                         "-f", f"owner={OWNER}", "-F", f"n={PROJECT}"))
    return data["data"]["user"]["projectV2"]


def changes(project, rows):
    if not project or project["closed"] or project["title"] not in (
        PROJECT_NAME, f"@{OWNER}'s untitled project"
    ):
        raise ValueError("Projet inattendu ou fermé.")
    if any((project.get(key) or {}).get("dataType") != "DATE" for key in ("a", "b")):
        raise ValueError("Les deux champs de dates sont requis.")
    items = {n["content"]["url"]: n for n in project["items"]["nodes"]
             if (n.get("content") or {}).get("url")}
    common = [PROJECT, "--owner", OWNER]
    commands = []
    for issue, (title, start, end) in rows.items():
        url = f"https://github.com/{REPO}/issues/{issue}"
        if url not in items or items[url]["content"]["title"] != title:
            raise ValueError(f"Ticket #{issue} manquant ou différent dans le projet.")
        for field, attr, date in zip(DATES, ("start", "end"), (start, end), strict=True):
            current = (items[url].get(attr) or {}).get("date")
            if current != date:
                commands.append(["project", "item-edit", *common, "--url", url,
                                 "--field", field, "--date", date])
    if project["title"] != PROJECT_NAME:
        commands.append(["project", "edit", *common, "--title", PROJECT_NAME])
    return commands


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Comparer au projet en lecture seule")
    mode.add_argument("--apply", action="store_true", help="Aligner le projet sur le tableau local")
    args = parser.parse_args()
    rows = plan((ROOT / "ROADMAP.md").read_text(encoding="utf-8"))
    for number, (title, start, end) in rows.items():
        print(f"#{number}  {start} -> {end}  {title}", flush=True)
    if not (args.check or args.apply):
        return
    commands = changes(read_project(), rows)
    print(f"{len(commands)} changement(s) pour le projet {OWNER}/{PROJECT}.")
    for command in commands:
        print("gh", *command)
        if args.apply:
            gh(*command)
    if args.check and commands:
        raise SystemExit(1)
    if args.apply and commands and changes(read_project(), rows):
        raise SystemExit("Les dates ou le titre n’ont pas tous été confirmés. Relancer --check.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        raise SystemExit(f"Synchronisation interrompue : {exc}") from None
